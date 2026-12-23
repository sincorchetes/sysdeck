# The smallest guest that can be frozen: a kernel and an initramfs of our own, nothing else (no root disk,
# no systemd, no network). The initramfs is a `/init` script that runs on busybox: it loads the four
# modules it needs (`kmod` loads them from the closure of modules that `makeModulesClosure` makes), mounts
# the data disk (`/dev/vda`, ext4) at `/data` and stays as the supervisor of two programs:
#
#   - `qemu-ga` on the channel `org.qemu.guest_agent.0`, started again a second after it ends, which is
#     what a service manager would do;
#   - a reader of the channel `sysdeck.test.control`, which kills the agent when the test says so
#     (`term` or `kill`): the only way to try an agent that dies while its guest is frozen, since a
#     frozen guest takes no command by the agent itself.
#
# What it measures is the agent, libvirt and polkit, not the rest of a guest (docs/design/backups.md,
# "Libvirt guest freeze, PR 6"). It is not made from a NixOS configuration: the initrd of NixOS is the one
# of systemd now, and has no hook to stay in. Used by `nix/tests/backups-guest.nix`.
{ pkgs }:

let
  kernel = pkgs.linuxPackages.kernel;
  moduleNames = [ "virtio_pci" "virtio_blk" "virtio_console" "ext4" ];
  modules = pkgs.makeModulesClosure {
    kernel = pkgs.aggregateModules [ kernel.modules or kernel ];
    rootModules = moduleNames;
    firmware = pkgs.runCommand "no-firmware" { } "mkdir -p $out";
  };
  # `kmod` first: the `modprobe` of busybox is not the one that takes `-d` as a root.
  tools = pkgs.lib.makeBinPath [ pkgs.kmod pkgs.busybox pkgs.qemu.ga ];
  init = pkgs.writeScript "init" ''
    #!${pkgs.busybox}/bin/sh
    export PATH=${tools}
    mkdir -p /proc /sys /dev /data /tmp /run /var
    ln -s /run /var/run
    mkdir -p /bin
    ln -s ${pkgs.busybox}/bin/sh /bin/sh
    mount -t proc proc /proc
    mount -t sysfs sysfs /sys
    mount -t devtmpfs devtmpfs /dev
    for module in ${toString moduleNames}; do
      modprobe -d ${modules} $module || echo "SYSDECK-GUEST: $module was not loaded: $(modprobe --version)"
    done
    for i in $(seq 1 100); do
      [ -d /sys/class/virtio-ports/vport0p1 ] && [ -b /dev/vda ] && break
      sleep 0.2
    done
    mount -t ext4 /dev/vda /data || echo "SYSDECK-GUEST: the data disk was not mounted"
    for port in /sys/class/virtio-ports/*; do
      case "$(cat $port/name 2>/dev/null)" in
        org.qemu.guest_agent.0) AGENT=/dev/$(basename $port) ;;
        sysdeck.test.control) CONTROL=/dev/$(basename $port) ;;
      esac
    done
    echo "SYSDECK-GUEST: agent=$AGENT control=$CONTROL"
    ( while true; do
        qemu-ga -m virtio-serial -p $AGENT -t /tmp &
        echo $! > /tmp/qga.pid
        wait $!
        echo "SYSDECK-GUEST: qemu-ga ended"
        sleep 1
      done ) &
    # The port is kept open: what the host writes while it is closed is lost with the connection.
    [ -n "$CONTROL" ] && ( while true; do
        exec 3< $CONTROL
        echo "SYSDECK-GUEST: control open"
        while read command <&3; do
          case "$command" in
            term) kill -TERM $(cat /tmp/qga.pid) ;;
            kill) kill -KILL $(cat /tmp/qga.pid) ;;
            # A write on the data disk, which does not end while the disk is frozen.
            write) ( echo x > /data/probe && echo "SYSDECK-GUEST: wrote" ) & ;;
          esac
        done
        exec 3<&-
        sleep 0.2
      done ) &
    # A heartbeat on the data disk: it writes every second and says so, and it stops while the disk is
    # frozen. The only measure of the state of the disk that needs no command to reach the guest.
    ( n=0; while true; do
        n=$((n + 1))
        echo $n > /data/beat && echo "SYSDECK-GUEST: beat $n"
        sleep 1
      done ) &
    echo "SYSDECK-GUEST: ready"
    while true; do sleep 3600; done
  '';
  initrd = pkgs.makeInitrd {
    name = "sysdeck-guest-initrd";
    contents = [ { object = init; symlink = "/init"; } ];
  };
in
{
  kernel = "${kernel}/bzImage";
  initrd = "${initrd}/initrd";
}
