{ pkgs ? import <nixpkgs> { } }:

# The freeze of the libvirt guests against what the unit tests could only assume (PR 6 of
# docs/design/backups.md, "Libvirt guest freeze"): a real libvirtd, a real polkit, a real `qemu-ga` in a
# real guest, and the unit of `packaging/` as the module of NixOS installs it. The guest is a kernel
# and an initramfs and nothing else (`fixtures/guest-image.nix`), with a data disk that is a file on a
# logical volume, so that the unit places it on the volume of the run.
#
# Each experiment prints `FINDING <key>: <what was seen>`, which the record keeps:
#   - the unit, end to end: the user, the socket, the placement on `vg0/images` and the rule of polkit
#     with `domain_uuid`: `freeze` leaves the guest frozen and `thaw` thaws it; the watchdog at 30 s and
#     a connection that closes thaw by themselves;
#   - polkit: the machine of the profile is allowed and another one is refused, for the same user;
#   - libvirt: what a second freeze and a second thaw answer, and a thaw of what is not frozen;
#   - the agent: whether it thaws by itself when libvirtd goes (30 s without it), and what a guest does
#     when its agent dies while it is frozen (a `SIGTERM` and a `SIGKILL`);
#   - the cost of a snapshot with a lot of dirty data on the host (LVM, Btrfs and ZFS).
#   nix-build nix/tests/backups-guest.nix
let
  inherit (pkgs) lib;
  programs = pkgs.callPackage ../package.nix {
    crates = [ "sysdeck-backup-guest-run" "sysdeck-libvirt-rpc" ];
  };
  guest = import ./fixtures/guest-image.nix { inherit pkgs; };
  uuidA = "11111111-2222-3333-4444-555555555555";
  uuidB = "66666666-7777-8888-9999-aaaaaaaaaaaa";
  imageDir = "/var/lib/libvirt/images";
  image = "${imageDir}/guest.img";
  # The pin that `sysdeck-backup-guest-run pin` must print: SHA-256 of the version and of the line of
  # the one disk (what it is, where, whether it is writable, each text with its length).
  diskLine = "file ${toString (lib.stringLength image)}:${image} rw";
  pin = builtins.hashString "sha256" "sysdeck-guest-disks-1\n${diskLine}";

  domain = name: uuid: disk: ''
    <domain type='@TYPE@'>
      <name>${name}</name>
      <uuid>${uuid}</uuid>
      <memory unit='MiB'>768</memory>
      <vcpu>1</vcpu>
      <features><acpi/><apic/></features>
      <os>
        <type arch='x86_64' machine='q35'>hvm</type>
        <kernel>${guest.kernel}</kernel>
        <initrd>${guest.initrd}</initrd>
        <cmdline>console=ttyS0 loglevel=7</cmdline>
      </os>
      <devices>
        <disk type='file' device='disk'>
          <driver name='qemu' type='raw'/>
          <source file='${disk}'/>
          <target dev='vda' bus='virtio'/>
        </disk>
        <channel type='unix'><target type='virtio' name='org.qemu.guest_agent.0'/></channel>
        <channel type='unix'>
          <source mode='bind' path='/run/${name}-control.sock'/>
          <target type='virtio' name='sysdeck.test.control'/>
        </channel>
        <serial type='file'><source path='/run/${name}.serial'/><target port='0'/></serial>
      </devices>
    </domain>
  '';

  # What the cycle does in one connection: freeze, wait until the test says, thaw. Or, with `quiet`,
  # freeze and then say nothing for as long as the watchdog takes; or `close`, freeze and go.
  client = ''
    import os, socket, sys, time
    mode = sys.argv[1]
    s = socket.socket(socket.AF_UNIX)
    s.connect("/run/sysdeck-backup-guest.sock")
    s.sendall(b"freeze 0000000000000001 vg0/images\n")
    f = s.makefile("r")
    print("REPLY1", f.readline().strip(), flush=True)
    if mode == "close":
        sys.exit(0)
    if mode == "thaw":
        while not os.path.exists("/tmp/thaw-now"):
            time.sleep(0.1)
        s.sendall(b"thaw\n")
    s.settimeout(60)
    print("REPLY2", f.readline().strip(), flush=True)
  '';
  # What the host says to the guest on its second channel.
  control = ''
    import socket, sys, time
    s = socket.socket(socket.AF_UNIX)
    s.connect("/run/g1-control.sock")
    s.sendall((sys.argv[1] + "\n").encode())
    # The connection is kept for a moment: the guest reads from its port, and what is still in the socket
    # when it closes is lost.
    time.sleep(1)
  '';
  # The program as a unit of another distribution starts it: `serve` and nothing after it, with a
  # connection as its input.
  unvouched = ''
    import socket, subprocess
    ours, theirs = socket.socketpair()
    ours.sendall(b"freeze 0000000000000001 vg0/images\n")
    done = subprocess.run(["${programs}/bin/sysdeck-backup-guest-run", "serve"],
                          stdin=theirs, stderr=subprocess.PIPE, text=True)
    theirs.close()
    ours.settimeout(5)
    print("EXIT", done.returncode)
    print(done.stderr)
    # A program that ended with the request unread leaves a reset, which is no answer either.
    try:
        said = ours.recv(64)
    except ConnectionResetError:
        said = b""
    print("REPLY", said)
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-backups-guest";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.package = programs;
    services.sysdeckd.package = programs;
    programs.sysdeck.machines = { enable = true; systemConnection.enable = true; };
    services.lvm.enable = true;
    boot.kernelModules = [ "dm_mod" "dm_snapshot" "ext4" "btrfs" ];
    boot.supportedFilesystems = [ "btrfs" "zfs" ];
    networking.hostId = "8425e349";
    services.sysdeckd.backups = {
      enable = true;
      volumes."vg0/images" = imageDir;
      quiesce.domains.${uuidA} = { inherit pin; onAgentFailure = "abort"; };
    };
    users.users.alice = { isNormalUser = true; uid = 1000; };
    virtualisation.emptyDiskImages = [ 1536 1024 512 ];
    virtualisation.memorySize = 4096;
    virtualisation.cores = 2;
    environment.etc."g1.xml".text = domain "g1" uuidA image;
    environment.etc."g2.xml".text = domain "g2" uuidB "${imageDir}/other.img";
    environment.etc."guest-client.py".text = client;
    environment.etc."guest-control.py".text = control;
    environment.etc."guest-unvouched.py".text = unvouched;
    environment.systemPackages = [ programs ] ++ (with pkgs; [
      python3 lvm2 e2fsprogs btrfs-progs util-linux coreutils
    ]);
  };

  testScript = ''
    UUID_A = "${uuidA}"
    UUID_B = "${uuidB}"
    PIN = "${pin}"
    IMAGES = "${imageDir}"
  '' + builtins.readFile ./fixtures/guest-test.py + ''

    # Where libvirt is not told to ask polkit about each call, the connection for writing is the
    # whole of libvirt, so the unit serves nothing (H4 of docs/design/security-audit.md). On NixOS
    # the configuration of libvirt is a file of the store, so the unit of the module is told that
    # polkit is asked (the module does not build a system where it is not), which is why the
    # experiments above could freeze. The program by itself, as the unit runs it elsewhere, finds
    # no configuration to read here: it must end with 2, say why, and answer nothing.
    machine.succeed("systemctl cat sysdeck-backup-guest-run@.service | grep -q 'sysdeck-backup-guest-run serve libvirt-asks-polkit$'")
    code, out = machine.execute(as_user("sysdeck-backup-guest", "python3 /etc/guest-unvouched.py") + " 2>&1")
    assert code == 0 and "EXIT 2" in out and "REPLY b'''" in out, (code, out)
    assert "libvirt is not told to ask polkit" in out, out
    finding("no_polkit_driver", "nothing is served and the program says why")
  '';
}
