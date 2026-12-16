# Volumes: RAID, LVM and Btrfs

Decided 2026-12-16 (asked for by the user, who chose to go step by step). The Volumes panel (`sysdeck-volumes`) manages the things that are made of disks: **RAID arrays** (this first step), then **LVM** and **Btrfs** (next steps, each its own tab and its own pull request). **ZFS** is not here: UDisks2 has no module for it and it needs a privileged service of our own, which is a separate decision (below).

## How it is built, and polkit

Everything goes through **UDisks2** (`org.freedesktop.UDisks2`, system bus) from the unprivileged TUI, exactly as the Disks panel does (`docs/design/storage-and-hardware.md`): **no daemon of ours, no capability and no polkit action of ours.** UDisks2 is a system service that asks polkit itself, with the actions it ships:

| What | polkit action | Default for the active session |
| --- | --- | --- |
| RAID arrays (start, stop, add, remove, check, make, delete) | `org.freedesktop.udisks2.manage-md-raid` | `auth_admin_keep` |
| LVM (next step) | `org.freedesktop.udisks2.lvm2.manage-lvm` | `auth_admin_keep` |
| Btrfs (next step) | `org.freedesktop.udisks2.btrfs.manage-btrfs` | `auth_admin_keep` |

Each change is sent with `ALLOW_INTERACTIVE_AUTH`, and only from the key press that confirms it, so the text polkit agent that the TUI registers asks the administrator's password on the terminal (see `docs/design/authorization.md`); `auth_admin_keep` keeps it for a few minutes. A machine that wants other rules changes the polkit rules of those actions, not this code. LVM and Btrfs are modules of UDisks2 that the system may not have loaded: the tab for each says so instead of failing.

## RAID

Arrays are the `org.freedesktop.UDisks2.MDRaid` objects. The tab lists name, level, size, state (stopped, healthy, degraded with how many devices are missing) and what it is doing (`check 42%`, `recover`...), and under the list the devices of the array under the cursor, each with its slot, its states (`in_sync`, `spare`, `faulty`...) and its read errors. While an array is working it is read every 3 seconds to show the progress, else every 10 seconds and whenever UDisks2 announces a change.

Keys: `s` starts a stopped array, or stops a running one after a `y`; `c` asks the array to check itself, repair, or stop what it is doing (`RequestSyncAction`); `a` adds a free disk (as a spare, or to grow it; `AddDevice`); `r` takes out a spare or failed disk (`RemoveDevice`); `n` makes an array (`Manager.MDRaidCreate`: level raid1, raid5, raid6, raid10, raid0 or raid4, a name, a chunk size and the disks chosen from those that are free); `x` deletes an array (`MDRaid.Delete`).

**Destructive barriers.** The same ones as the Disks panel, for the devices of arrays:

- A device may be given to an array only if it is not read-only, is at least 64 MiB, has no partition table (its partitions are offered instead), belongs to no array, volume group or other volume (`IdUsage` is not `raid`, not the face of another array, not the contents of a locked volume) and nothing in its tree is mounted, active swap or opened. A device that has a filesystem is offered, marked in the list with what will be erased.
- Nothing is stopped or deleted while the face of the array, or what hangs from it (partitions, the contents of a locked volume), is mounted, in use as swap or opened; and nothing with `/`, `/boot`, `/boot/efi`, `/efi`, `/nix`, `/nix/store`, `/usr` or `/var` in its tree is ever touched (`safety.rs`).
- Only a spare or failed disk is taken out, so a healthy array is never degraded by a key press.
- **Making and deleting need the name typed** (`confirm_new`, `confirm_delete`), and a `y` is needed to stop. A name that does not match does nothing.
- **Anti-TOCTOU.** Right before a change is sent, the arrays and devices are read again and checked against what the user saw: a device is the same one (object, device name and size), an array has the same UUID and level, free disks are still free, the level has enough devices, a mirror has no chunk size, and no device was chosen twice. A change that no longer fits is aborted with the reason.
- Every object path sent is checked to be under `/org/freedesktop/UDisks2/mdraid/` or `/org/freedesktop/UDisks2/block_devices/` and without `..`, names of arrays are 1 to 32 letters, digits, `.`, `-` or `_`, and what UDisks2 says (names, labels) is cleaned of control characters and bounded (32 arrays, 64 devices each, 512 block devices).

**Not verified on real disks:** the tests run against a fake UDisks2 on a private bus (the calls, their arguments and that polkit was allowed to ask), not against arrays. Try it first with loop devices.

## ZFS (not built)

UDisks2 does not manage ZFS pools, so there is no D-Bus API to ask. The only ways are to run `zpool` and `zfs` as root, which needs a service of our own with a polkit action of our own (like `sysdeck-ufwd` or `sysdeck-sysctld`), running with the least it needs and with the arguments built by us, never a shell. That adds a new privileged binary, so it is decided on its own before anything is written, with what it may do (list, scrub, create a pool, snapshots, datasets) and what it may not.
