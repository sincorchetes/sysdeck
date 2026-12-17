{ pkgs
  # Where the programs are: a folder with `sysdeck-zfsd`, `sysdeck-zfs-run` and `real_check`,
  # shared with the virtual machine. Built in the shell of the repository with:
  #   cargo build -p sysdeck-zfsd -p sysdeck-volumes --example real_check \
  #       --features sysdeck-volumes/real-check
  # and copied there. The folder is outside the store, so the test is run with its `driver`
  # (not `nix build` of the test), outside the sandbox:
  #   nix build --impure -o /tmp/volumes-driver --expr \
  #     '(import ./nix/tests/volumes.nix { pkgs = import <nixpkgs> { }; }).driver'
  #   /tmp/volumes-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# Boots NixOS with the real UDisks2, polkit, ZFS, Btrfs and cryptsetup, the real services of
# sysdeck (`sysdeck-zfsd` and the six units of `sysdeck-zfs-run`, from `packaging/`), and empty
# virtual disks; and runs the checks of `sysdeck_volumes::real_check` on them as root: what the
# fakes of the unit tests could not say. The disks are erased.
let
  libexec = "/mnt/bin";
  classes = [ "read" "dataset" "pool" "create" "destroy" "key" ];

  # The units, the D-Bus files and the polkit actions as `packaging/Makefile` installs them.
  units = pkgs.runCommand "sysdeck-zfsd-files" { } ''
    mkdir -p $out/lib/systemd/system $out/share/dbus-1/system.d \
      $out/share/dbus-1/system-services $out/share/polkit-1/actions
    for f in ${../../packaging/systemd}/sysdeck-zfs*; do
      name=$(basename "$f")
      sed 's|@LIBEXECDIR@|${libexec}|g' "$f" > "$out/lib/systemd/system/''${name%.in}"
    done
    sed -e 's|@BUS@|org.sysdeck.Zfs1|g' -e 's|@USER@|sysdeck-zfs|g' \
      ${../../packaging/dbus/bus.conf.in} > $out/share/dbus-1/system.d/org.sysdeck.Zfs1.conf
    sed -e 's|@BUS@|org.sysdeck.Zfs1|g' -e 's|@USER@|sysdeck-zfs|g' \
      -e 's|@UNIT@|sysdeck-zfsd|g' -e 's|@LIBEXECDIR@|${libexec}|g' \
      ${../../packaging/dbus/bus.service.in} > $out/share/dbus-1/system-services/org.sysdeck.Zfs1.service
    cp ${../../data/polkit/org.sysdeck.policy} $out/share/polkit-1/actions/
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-volumes";

  nodes.machine = { pkgs, ... }: {
    boot.supportedFilesystems = [ "zfs" "btrfs" ];
    boot.zfs.forceImportRoot = false;
    # RAID and LVM: the array tools and LVM.
    boot.swraid.enable = true;
    # UDisks2 of nixpkgs has no `modprobe` in its fixed path, and `mdadm` asks for it when the
    # module is not there ("Can't load kernel module md_mod"): so the modules are loaded.
    boot.kernelModules = [ "md_mod" "raid0" "raid1" "raid10" "raid456" "dm_snapshot" "dm_mod" ];
    services.lvm.enable = true;
    # UDisks2 of nixpkgs sets its own PATH, fixed when it is built, with the tools of the
    # filesystems and neither `mdadm` nor `lvm`: found on the first run of the machine, where a
    # new array and a new group failed with "The mdadm utility is not available". So here it is
    # built with them, which is also what a NixOS that wants the RAID and LVM tabs has to do.
    services.udisks2.package = pkgs.udisks2.overrideAttrs (old: {
      postPatch = (old.postPatch or "") + ''
        sed -i 's|g_setenv ("PATH", "\(.*\)", TRUE);|g_setenv ("PATH", "\1:${pkgs.mdadm}/bin:${pkgs.lvm2.bin}/bin", TRUE);|' src/main.c
      '';
    });
    networking.hostId = "8425e349";

    services.udisks2 = {
      enable = true;
      settings."udisks2.conf".udisks2 = {
        modules = [ "*" ];
        modules_load_preference = "ondemand";
      };
    };
    # Root may do what the actions ask: the tests are not about who is asked for a password.
    security.polkit.enable = true;
    security.polkit.extraConfig = ''
      polkit.addRule(function (action, subject) {
        if (subject.user == "root") { return polkit.Result.YES; }
      });
    '';

    users.groups.sysdeck-zfs = { };
    users.users.sysdeck-zfs = { isSystemUser = true; group = "sysdeck-zfs"; };
    systemd.packages = [ units ];
    systemd.targets.sockets.wants = map (c: "sysdeck-zfs-run-${c}.socket") classes;
    services.dbus.packages = [ units ];
    environment.systemPackages = [ units pkgs.cryptsetup pkgs.btrfs-progs pkgs.util-linux ];
    environment.pathsToLink = [ "/share/polkit-1" ];

    virtualisation = {
      memorySize = 3072;
      cores = 2;
      # vdb to vdq, 512 MiB each: three for Btrfs, two for ZFS, two for LUKS, three for RAID and
      # two for LVM, and two for the Btrfs tab and one for the ZFS tab driven with the keyboard.
      emptyDiskImages = [ 512 512 512 512 512 512 512 512 512 512 512 512 512 512 512 512 ];
      sharedDirectories.bin = { source = binDir; target = libexec; };
    };
  };

  testScript = ''
    import os

    machine.wait_for_unit("multi-user.target")
    machine.succeed("modprobe zfs")
    machine.succeed("test -c /dev/zfs")
    print(machine.succeed("lsblk -o NAME,SIZE,TYPE; ls -l ${libexec}"))
    machine.succeed("systemctl start udisks2.service")
    machine.wait_for_unit("udisks2.service")

    checks = [
        ("btrfs", "/dev/vdb /dev/vdc /dev/vdd"),
        ("zfs", "/dev/vde /dev/vdf"),
        ("luks", "/dev/vdg /dev/vdh"),
        ("raid", "/dev/vdi /dev/vdj /dev/vdk"),
        ("lvm", "/dev/vdl /dev/vdm"),
        ("tui-btrfs", "/dev/vdn /dev/vdo"),
        ("tui-zfs", "/dev/vdp"),
    ]
    # `VOLUMES_ONLY="raid lvm"` runs only those, to look at one while it is being fixed.
    only = os.environ.get("VOLUMES_ONLY", "").split()
    checks = [c for c in checks if not only or c[0] in only]
    failed = []
    for name, devices in checks:
        status, output = machine.execute(f"${libexec}/real_check {name} {devices} 2>&1")
        print(f"===== {name} (exit {status}) =====\n{output}")
        if name == "lvm" and status != 0:
            print(machine.execute("lvm pvs 2>&1; lvm vgs 2>&1; busctl tree org.freedesktop.UDisks2 2>&1 | grep -i vg")[1])
        if status != 0:
            failed.append(name)

    print(machine.execute("journalctl -u 'sysdeck-zfs*' -u udisks2 --no-pager -o cat | tail -200")[1])
    assert not failed, f"checks that failed: {failed}"
  '';
}
