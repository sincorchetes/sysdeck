# Guests with a graphics card passed through

`amd-guest.*` and `nvidia-guest.*` are NixOS machines that run `sysdeck-wm` on a real card of the
host, to try what a virtual card cannot show. Each has a `.nix` (the system), an `-image.nix`
(its disk) and a `.xml` (the libvirt domain). They are never set to start with the host.

## The NVIDIA one (`sysdeck-nvidia`, open kernel modules)

The card (`01:00.0` and its sound function `01:00.1`) must be bound to `vfio-pci` on the host.

```
nix-build nix/vm/nvidia-image.nix -o <somewhere>/nvidia-guest
cp --no-preserve=mode <somewhere>/nvidia-guest/nixos.qcow2 vms/nvidia.qcow2
virsh -c qemu:///system define nix/vm/nvidia-guest.xml
virsh -c qemu:///system start sysdeck-nvidia
```

To load a rebuilt disk: `virsh destroy sysdeck-nvidia`, copy the image again, `start`.

With no monitor the driver refuses a bare `video=` mode, so `HDMI-A-1` has a made-up 1080p60
EDID (`hardware.display`). Nothing about tearing or a real monitor can be measured here.

## Driving a guest

Nobody logs in; the machine is driven with the guest agent of QEMU, as root:

- Run a program: `virsh qemu-agent-command sysdeck-nvidia '{"execute":"guest-exec","arguments":{"path":"/run/current-system/sw/bin/<program>","arg":[...],"capture-output":true}}'`
  gives a `pid`; `guest-exec-status` with that pid gives `exitcode`, `out-data` and `err-data`
  in base64. Read the status once: a second call says the pid does not exist.
- As the session user, with an X11 program: `runuser -u alice -- env XDG_RUNTIME_DIR=/run/user/1000
  WAYLAND_DISPLAY=wayland-1 DISPLAY=:0 <program>`.
- Keys: `ydotool key <code>:1 <code>:0` with `YDOTOOL_SOCKET=/run/ydotoold/socket`.
- A screenshot: `Print` (code 99) asks for an area, `Enter` (28) takes all of it. The PNG lands in
  `/home/alice/Pictures/Screenshots/`; fetch it with `guest-file-open`, `guest-file-read` and
  `guest-file-close` (`buf-b64` is base64).
- The journal: `journalctl -b --no-pager -g '<regex>'` through `guest-exec`.
