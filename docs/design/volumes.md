# Volumes: RAID, LVM, Btrfs and ZFS

Decided 2026-12-16 (asked for by the user, who chose to go step by step). The Volumes panel (`sysdeck-volumes`) manages the things that are made of disks: **RAID arrays** and **LVM** and **Btrfs** (built; each is a tab and its own pull request). **ZFS** is not here: UDisks2 has no module for it and it needs a privileged service of our own, which is a separate decision (below).

## How it is built, and polkit

Everything goes through **UDisks2** (`org.freedesktop.UDisks2`, system bus) from the unprivileged TUI, exactly as the Disks panel does (`docs/design/storage-and-hardware.md`): **no daemon of ours, no capability and no polkit action of ours.** UDisks2 is a system service that asks polkit itself, with the actions it ships:

| What | polkit action | Default for the active session |
| --- | --- | --- |
| RAID arrays (start, stop, add, remove, check, make, delete) | `org.freedesktop.udisks2.manage-md-raid` | `auth_admin_keep` |
| LVM (volume groups and volumes) | `org.freedesktop.udisks2.lvm2.manage-lvm` | `auth_admin_keep` |
| Btrfs | `org.freedesktop.udisks2.btrfs.manage-btrfs` | `auth_admin_keep` |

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

**Verified on a real system (2026-12-17), in the virtual machine of `nix/tests/volumes.nix`:** making a RAID1 array, its listing, a check (refused while the first synchronization goes on, as it should), adding a spare and taking it out, stopping, starting, refusing an array that is not the one chosen, deleting it, and its disks being free again. It needs `md_mod` loaded and UDisks2 able to start `mdadm` (see "The virtual machine").

## LVM

Decided 2026-12-16. The LVM tab works on the **LVM2 module of UDisks2** (`org.freedesktop.UDisks2.Manager.LVM2`, `VolumeGroup`, `LogicalVolume`, `PhysicalVolume`), under the polkit action `org.freedesktop.udisks2.lvm2.manage-lvm`; if the module is not loaded the tab says UDisks2 does not offer it. A single list shows each volume group, its logical volumes and its devices (physical volumes), with size, free space and state (devices missing, active or not, how much of a device is used).

Keys, by the line the cursor is on. **Anywhere:** `n` makes a group of free disks (`VolumeGroupCreate`, name typed and confirmed by typing it again). **A group:** `a` adds a free disk (`AddDevice`), `v` makes a plain volume of a size (`CreatePlainVolume`; `max` is all the free space), `x` deletes the group and its volumes and wipes the mark of its devices (`Delete` with `wipe`), after typing its name. **A volume:** `s` activates it, or deactivates it after a `y` (`Activate`, `Deactivate`), `z` makes it bigger (`Resize`) and then grows the filesystem on it if it has one (`Filesystem.Resize(0)`, the same order the Disks panel uses for a partition), `p` makes a snapshot (`CreateSnapshot`), `x` deletes it after typing its name (`Delete`). **A device:** `m` moves what the volumes keep on it to the other devices of the group (`EmptyDevice`, only if they have the room), `r` takes out a device that no volume uses and wipes its mark (`RemoveDevice`), both after a `y`.

**Barriers.** The ones of the RAID tab (nothing the system stands on, nothing in use, the target read again and pinned right before the change: the UUID of a group or a volume, the device, its size), and these of its own:

- **A volume is only made bigger.** Making one smaller would cut off what is on it, because UDisks2 resizes the volume and not what is inside; it is refused.
- **Only plain volumes are changed** (`Type` is `block`); pools, thin volumes, caches and VDO are shown, not touched.
- A group is deleted only when none of its volumes is mounted, in use as swap or opened; the same for a volume that is deleted or deactivated. `/`, `/boot`, `/nix`, `/usr` and `/var` are never touched.
- A device is taken out of a group only when it keeps no data, and is emptied only when the other devices have room for it.
- The face of a volume (a block device that is a logical volume, `/dev/dm-*`) is **never offered as a free disk** for an array, a group, a Btrfs or a ZFS pool: UDisks2 says which block devices are volumes (`Block.LVM2`) and device-mapper names are refused as well. **One exception (decided 2026-12-16):** the opened contents of a LUKS volume (`Block.CryptoBackingDevice` set, not a logical volume) is a disk like another and is offered, marked `unlocked LUKS`, with the same checks (not mounted, not in use). It lasts only while the volume is unlocked, and the Disks panel will not lock one that is in use.
- Names of groups and volumes are 1 to 64 letters, digits, `_`, `.`, `+` and `-`, not starting with a sign; sizes are a number with `K`, `M`, `G` or `T` (powers of 1024) or `max`; object paths sent are under `/org/freedesktop/UDisks2/lvm/` (one segment for a group, two for a volume) or `/org/freedesktop/UDisks2/block_devices/`, with no `..`.

**Found while building it:** the manager of UDisks2 that makes arrays and groups is the object `/org/freedesktop/UDisks2/Manager`, not the root; the RAID tab was calling it on the root (the fake it was tried against served it there too), which a real UDisks2 would have refused. It is fixed, and the tests serve it where UDisks2 does.

**Verified on a real system (2026-12-17), in the same virtual machine:** a volume group made and grown with a second disk, a volume made, made bigger and given a snapshot, deactivated and activated, refusing a group that is not the one chosen, and everything taken away. **It found that the tab could not have worked:** the objects of UDisks2 are under `/org/freedesktop/UDisks2/lvm/`, not `lvm2/` as the fake that the tab was written against had them, so no group was ever listed; and that `LogicalVolume.Resize` takes `(t, a{sv})`, without the list of devices that was sent.

## Btrfs

Decided 2026-12-16. The Btrfs tab works on the **Btrfs module of UDisks2** (`Manager.BTRFS`, `Filesystem.BTRFS`), under the polkit action `org.freedesktop.udisks2.btrfs.manage-btrfs`; if the module is not loaded the tab says there are no filesystems or that UDisks2 does not offer it. A single list shows each filesystem (one per UUID, however many devices it has) with its size, what it uses and where it is mounted, and under it its subvolumes (`GetSubvolumes`, read only while it is mounted).

Keys, by the line the cursor is on. **Anywhere:** `n` makes a filesystem of free disks (`CreateVolume`), with the label, the data level and the metadata level chosen in the form and confirmed by typing the label; the devices needed by the levels are checked before it is sent. **A filesystem:** `a` adds a free disk (`AddDevice`), `r` takes out one of its devices (`RemoveDevice`, never the only one), `v` makes a subvolume (`CreateSubvolume`), `l` changes the label (`SetLabel`). **A subvolume:** `p` makes a snapshot, read-only unless turned off (`CreateSnapshot`), `x` removes it after typing its place (`RemoveSubvolume`).

**Barriers.** The ones of the RAID tab (nothing the system stands on, nothing in use, the target read again and pinned right before the change), and these of its own:

- **The filesystem is pinned by its UUID** and a subvolume by its id **and** its path, read again right before the change, so a filesystem or a subvolume that changed after the user chose it is refused.
- Subvolumes and devices are only changed while the filesystem is **mounted** (UDisks2 works through the mount; the tab says to mount it from the Disks panel). **A label is the other way round** (found on a real UDisks2 on 2026-12-17): it is only changed while the filesystem is **not** mounted, because `btrfs filesystem label` refuses a mounted device; the tab says to unmount it.
- A label is 1 to 64 characters with no control characters; a subvolume place is up to 200 characters of letters, digits, `.`, `_`, `@`, `+`, `-`, joined by `/`, never absolute and never with `.` or `..` in it.
- The levels offered are a fixed list (`single`, `raid0`, `raid1`, `raid10`, `raid5`, `raid6` for data; the same and `dup` for metadata), and the form refuses fewer devices than the levels need.
- Counts are bounded before anything is allocated: 16 filesystems, 32 devices each, 256 subvolumes each; the list read from UDisks2 is untrusted.

**Verified on a real system (2026-12-17), in the virtual machine of `nix/tests/volumes.nix`:** making a RAID1 filesystem, mounting it, subvolumes, a read-only snapshot, the label, adding and taking out a device, removing subvolumes and refusing a filesystem that is not the one chosen. What it found that the fakes had hidden, now fixed: UDisks2 loads the LVM2 and Btrfs modules only when a client calls `Manager.EnableModules(true)` (`Conn::connect` now does); `Manager.BTRFS.CreateVolume` answers nothing, so the filesystem is read by its label afterwards; and a label cannot be changed while mounted.

## ZFS

Decided 2026-12-16 (the user approved the design below before any code, including the three-action split of polkit and leaving destroying pools and rollback for later). UDisks2 does not manage ZFS pools and there is no D-Bus API, so the only way is to run `zpool` and `zfs` as root. That is a **new privileged binary**, built like `sysdeck-ufwd` (`docs/design/firewall.md`), with its own polkit actions. It is built in three pull requests: this record, then the service (built: `sysdeck-zfsd` and `sysdeck-zfs-run`, with the contract in `sysdeck_core::zfs`, the units, the polkit actions and the user `sysdeck-zfs`), then the tab (built).

**Two programs, and the second in six.** **`sysdeck-zfsd`** (`org.sysdeck.Zfs1` at `/org/sysdeck/Zfs1`, user `sysdeck-zfs`, no capability, no network, nothing to write) validates the request, asks polkit and writes it to the journal with the caller's uid. **`sysdeck-zfs-run`** is started by systemd for each connection on `/run/sysdeck-zfs.sock` (only the group `sysdeck-zfs`), checks the request again and runs `zpool` or `zfs` with an argument list built by us: **no shell, a cleared environment, never `-f`**. It is a documented exception to "no process forks", like `sysdeck-ufw-run`. One line each way, bounded, and the runner trusts nothing of it.

**Sub-services (decided 2026-12-16 at the user's request, to hold each capability apart).** `sysdeck-zfs-run` is not one program with the union of what it may need: it is **six units**, one for each **class** of request, each on its own socket (`/run/sysdeck-zfs-<class>.sock`, group `sysdeck-zfs`) and each refusing a request of any other class whatever reaches it (the same binary, started as `sysdeck-zfs-run <class>`). `sysdeck-zfsd` sends each request to the socket of its class (`Request::class()`, once in `sysdeck_core::zfs`), so a request is never run by a unit that holds more than it needs.

| Class | Requests | Capability | Devices | Polkit action |
| --- | --- | --- | --- | --- |
| `read` | list | **none**, and not root (`DynamicUser`) | `/dev/zfs` | `org.sysdeck.zfs.read` |
| `dataset` | make a dataset, set a property, make a snapshot | `CAP_SYS_ADMIN` | `/dev/zfs` | `org.sysdeck.zfs.manage` |
| `pool` | scrub, stop a scrub, export | `CAP_SYS_ADMIN` | `/dev/zfs` | `org.sysdeck.zfs.manage` |
| `create` | make a pool | `CAP_SYS_ADMIN` | `/dev/zfs` and **block devices (the only one)** | `org.sysdeck.zfs.manage` |
| `destroy` | destroy a dataset or a snapshot | `CAP_SYS_ADMIN` | `/dev/zfs` | `org.sysdeck.zfs.destroy` |
| `key` | make an encrypted dataset, load a key, unload it | `CAP_SYS_ADMIN` | `/dev/zfs` | `org.sysdeck.zfs.key` |

Every unit is also: no network and no Unix sockets (only netlink, for udev), `ProtectSystem=strict` with nothing writable, `DevicePolicy=closed`, no `kill`, no core files. `tests/units.rs` of `sysdeck-zfsd` checks each unit against this table, so that one that takes a capability or a device it should not fails the build.

**Encryption (decided 2026-12-16).** ZFS native encryption is supported by passphrase only: an encrypted dataset is made with `zfs create -u -o encryption=aes-256-gcm -o keyformat=passphrase -o keylocation=prompt`, and its key is loaded (`zfs load-key`) and unloaded (`zfs unload-key`) from the tab. Key files, raw and hex keys, `keylocation` to a file or an address, `change-key` and encrypting a pool's root are not offered. The listing says if a dataset is encrypted and if its key is loaded. The passphrase is handled so that:

- It is **8 to 512 bytes of text with no control character** (what ZFS takes), checked by `Passphrase` once for everyone.
- It travels only in a request of the `key` class and reaches `zfs` on its **standard input**, in one line, never as an argument and never in a file; the polkit action `org.sysdeck.zfs.key` is `auth_admin` (asked every time, not kept).
- It is wiped when dropped (`Zeroizing`), shown by `Debug` as `<hidden>`, and the journal and the text of the request say `<hidden>` in its place (`Request::describe`).
- **Not in a bus message** (decided 2026-12-17, to take away what the first version left): the passphrase does not travel as an argument of D-Bus, which the bus daemon sees and zbus keeps in strings nobody wipes. The tab writes it into a pipe (`Passphrase::into_pipe`), closes the writing end, and sends the **read end as a file descriptor** (`RunWithSecret`, `h`); the message holds only the words. The service takes it with `Passphrase::from_pipe`: the pipe is set non-blocking and must already be written and closed, so a caller that keeps it open and empty gets an error and cannot hold the service; at most 512 bytes, checked as always. `Run` refuses a request that has a passphrase, so there is no second way in. The passphrase then goes to the runner of the `key` class on its socket, in memory that is wiped (`Zeroizing`), and to `zfs` on its standard input.
- **In the box of the tab:** the form that asks for it is `OptionRow::secret` of `sysdeck-panel`, which now has all the room it will need from the start (so typing never moves it and leaves a copy in the memory it came from) and **wipes the whole of its memory when the row goes**, which is when the form closes. The tab copies what it needs into a `Zeroizing` and the copy is wiped when the request is made.
- **What is left:** the pipe is a page of kernel memory until it is read, and the stack and registers while one of our processes handles the text; a process that can read the memory of the service or of the tab (root, or whoever debugs them) reads the passphrase, as with any program that is given one. The socket of the class is reachable only by the group `sysdeck-zfs`.
- Core files are off for every unit.

**Polkit actions:** `org.sysdeck.zfs.read` (list), `org.sysdeck.zfs.manage` (everything that can be undone) and `org.sysdeck.zfs.destroy` (only what loses data), all `auth_admin_keep`, apart so that a machine can ask for more for each; and `org.sysdeck.zfs.key` (passphrases), `auth_admin`.

**What it may do:**

- **List:** pools (health, size, allocated, vdevs, state of the last scrub) and datasets and snapshots (used, available, mountpoint, guid).
- **Pools:** start or stop a scrub, create one (stripe, `mirror`, `raidz1`, `raidz2`, `raidz3` of whole free disks) and export one.
- **Datasets:** create (`zfs create -u`, not mounted), change a property from a **closed list** (`compression`, `quota`, `reservation`, `recordsize`, `atime`, `mountpoint`, with the values each takes checked by us), destroy.
- **Snapshots:** create and destroy, one at a time.

**What it may never do:** pass free text to ZFS (names are 1 to 200 characters of letters, digits, `_ . : -` and `/` for a dataset, never starting with `-`, `/` or a digit, never `.`/`..`; snapshot names have no `/`; a mountpoint is `none`, `legacy` or an absolute path with no `..`, never `/` itself nor under `/boot`, `/nix`, `/usr`, `/var`, `/etc`, `/proc`, `/sys`, `/dev`, `/run`, `/bin`, `/sbin`, `/lib` or `/root`); `-f`, `-r`, `-R` (nothing recursive, so a dataset with children or snapshots is refused, not destroyed); `send` and `receive`; `import` (a pool is only exported here, so importing is done by the system); `zfs allow` and `unallow`; key files, `change-key` and any key that is not a passphrase; rollback and destroying pools (**not in the first version**, decided later on their own).

**Barriers**, the ones of the other tabs and these of its own:

- **Pinned and re-read.** The runner re-reads what it is to change right before acting and compares the **guid** of the pool or dataset the user chose (and for a snapshot its guid and its dataset), so what was confirmed is what is changed. A pool that is not `ONLINE` is not changed.
- **Disks.** A device for a new pool is a whole disk under `/dev` that is a block device, has no partition in use, no holder in `/sys/class/block/<name>/holders` and no mount; ZFS itself refuses a disk with a filesystem or another pool on it because `-f` is never sent. The TUI also checks it against UDisks2 first, as for RAID and LVM, and never offers a face of a volume.
- **Typed confirmation** for destroying a dataset or a snapshot (its name); `y` for the rest.
- **Bounded** counts and lengths of everything read from `zpool`/`zfs` (pools, datasets, snapshots, lines, bytes): its output is untrusted.
- **Journal:** every request, accepted or not, with who asked.

**Mounting.** The runner is in a mount namespace of its own (`ProtectSystem=strict`), so what it mounts is not seen by the rest of the system. Because of that **datasets are made unmounted** (`zfs create -u`, and a pool with `-O mountpoint=none`) and mounting is left to the system (`zfs-mount.service`, which the TUI can restart through systemd with its own polkit). Changing the `mountpoint` of a mounted dataset is applied by the system at the next mount, not by us. **Built 2026-12-18:** the list says for each dataset with a real path whether it is mounted now (`mounted`), and `m` in the tab asks systemd to restart `zfs-mount.service` (`zfs mount -a`; polkit `manage-units` asks for the password). It mounts everything that is not mounted; there is no mount or unmount of one dataset, which would need a class of the runner without a mount namespace of its own (not decided).

**Where a dataset may be mounted** (2026-12-30, audit A-23). The text of a mountpoint was checked against fourteen places the system stands on, and `/lib64`, `/lib32`, `/libx32`, `/efi`, `/opt` and `/tmp` were not among them: they are now (`/home`, `/mnt`, `/media` and `/srv` stay allowed, where a dataset is meant to go). And the text is not enough, since `zfs-mount.service` mounts as root and a link anywhere in the path would put the dataset where the text does not say: right before `zfs set mountpoint=`, the runner walks the path on the disk (`zfs::mountpoint::plain_on_disk`), and refuses it if any part that is there is a link, or if a folder on the way is not root's or may be written by its group or the others. What is not there yet is made by ZFS, as root, when it mounts. The runner looks at the disk through its own namespace, where `/home` may be hidden: a path under a home is then only checked up to it.

**Capability.** `zpool` and `zfs` ask `CAP_SYS_ADMIN` of the kernel for their ioctls on `/dev/zfs`, and that is a broad one. So each unit that needs it gives the runner only that (the `read` one has none), **no network, no Unix sockets** (so it cannot reach D-Bus or systemd and leave the sandbox), `DeviceAllow` for `/dev/zfs` (and for block devices only in the `create` class), `~kill` in the system calls, and **no write access at all**: a pool is made with `-o cachefile=none`, because the cache lives in `/etc/zfs`, which also holds scripts that root runs, so the system finds the pools by scanning when it starts. Whether `zpool export` is content without a cache file it can write is not verified. **Residual risk:** whoever took over `sysdeck-zfs-run` could change the pools at will, which is what the actions of polkit and the journal are there for.

**On NixOS** (2026-12-18): `services.sysdeckd.zfs.enable` (`nix/zfs-module.nix`) installs the service, the six units, the bus files and the user from the files of `packaging/`; it is off by default and needs ZFS in the system. NixOS declares pools and mounts, so the tab is above all for looking; what it changes by hand can be undone by the next rebuild. **Not verified on a real system:** the tests use a fake runner and the sandbox of the units has not been run; the behavior of `zpool` and `zfs` is read from their manuals.

**The tab** (built 2026-12-16). One list: each pool (health, size, allocated, and the line of its last scrub), under it its datasets by name, and under each dataset its snapshots. The tab talks only to `sysdeck-zfsd` (`org.sysdeck.Zfs1`, method `Run`) and, to offer free disks for a new pool, to UDisks2 (without it ZFS is still listed, only no disk is offered). The first reading may ask for the password (the polkit action `org.sysdeck.zfs.read` is `auth_admin_keep`); the ones after it, every 10 s (every 3 s while a scrub goes on), do not, so when the authorization lapses the tab says so and `r` reads again asking for it.

Keys, by the line the cursor is on. **Anywhere:** `n` makes a pool of free disks (name, layout, the disks ticked; confirmed by typing the name), `r` reads again. **A pool:** `s` starts a scrub, or stops the one that is going on, `e` exports it after a `y`, `d` makes a dataset in it. **A dataset:** `d` makes a dataset inside it, `t` makes a snapshot, `p` changes a property of the closed list, `x` destroys it after typing its name. **A snapshot:** `x` destroys it after typing its name. `l` loads the key of a locked dataset (it asks the passphrase) and `u` unloads the key of an encrypted one after a `y`; the form of a new dataset has a toggle for encrypting it, with the passphrase typed twice. A dataset says `encrypted`, or `locked` while its key is not loaded. The root dataset of a pool is never destroyed from here.

What is asked is the guid of what was chosen: the tab sends it, and `sysdeck-zfs-run` compares it with the live one right before acting (anti-TOCTOU), so a dataset renamed or replaced after the user chose it is refused.

## The virtual machine

`nix/tests/volumes.nix` boots NixOS with the real UDisks2, polkit, ZFS, Btrfs, LVM, `mdadm` and cryptsetup, the real services of sysdeck (`sysdeck-zfsd` and the six units of `sysdeck-zfs-run`, from `packaging/`, with their sandbox) and sixteen empty virtual disks, and runs `sysdeck_volumes::real_check` (the `real-check` feature and the `real_check` example, which **change disks** and are for this machine only). Each step prints `PASS` or `FAIL` with what it saw. How to run it is at the top of the file: the programs are built with `cargo`, copied to a folder the machine shares, and the `driver` of the test is run outside the sandbox. `VOLUMES_ONLY="raid lvm"` runs only those.

**Result of 2026-12-17: 154 steps, 0 failed**, in seven checks: `btrfs`, `zfs`, `luks`, `raid`, `lvm`, and two that drive the panel as a person does (`tui-btrfs`, `tui-zfs`).

- **With the keyboard** (`real_check/tui.rs`: only the public API of the panel, which gets keys, draws a screen and runs the jobs it asks for, as the shell does): a Btrfs filesystem made with `n` and confirmed by typing its label, a subvolume with `v`, a snapshot with `p`, the snapshot removed with `x`, and the label refused while it is mounted; and in ZFS a pool, a dataset, an encrypted dataset with its passphrase typed twice (which is not on the screen), its key unloaded with `u` and loaded with `l` after a wrong passphrase, a snapshot, everything destroyed by typing its name, and the pool exported.
- **ZFS** (the sandbox of all six units, a mirror pool, datasets, a property, a snapshot, a scrub, an encrypted dataset with its key unloaded, refused with a wrong passphrase and loaded with the right one, destroying, and `zpool export` with no cache file) works as designed: `zfs create` reads the passphrase on its standard input with `keylocation=prompt`, the `read` class lists with no capability and not as root, and what must be refused is. The passphrase reaches `RunWithSecret` as a file descriptor on the real bus daemon.
- **LUKS:** the opened contents of a LUKS2 volume is offered as a disk (UDisks2 names it `/dev/mapper/luks-...`, which the filter of the face of a volume did not expect and now does), a ZFS pool and a Btrfs filesystem are made on it, it is **not locked while either is in use**, and it is locked once the pool is exported. `Block.Format` with a passphrase leaves the new LUKS volume unlocked.
- **RAID and LVM:** see their sections. Every step of the two passes.

**What the machine found that the fakes had hidden, all fixed:** the LVM2 and Btrfs modules of UDisks2 are only loaded when a client calls `EnableModules`; `Manager.BTRFS.CreateVolume` answers nothing; a Btrfs label is changed only while it is not mounted; the opened contents of a LUKS volume are `/dev/mapper/...`; the objects of LVM are under `/lvm/`, not `/lvm2/`; `LogicalVolume.Resize` takes no list of devices; and UDisks2 reports its errors at length, whose last words are the ones that help (the bound of 128 characters that cut them is now 480).

**On NixOS** (not a fault of sysdeck, and what whoever wants RAID and LVM there must know): the UDisks2 of nixpkgs **fixes its own `PATH` when it is built**, with the tools of the filesystems and without `mdadm`, `lvm` or `modprobe`, so a new array or group fails with "The 'mdadm' utility is not available" and the unit cannot change it. The machine builds UDisks2 with `mdadm` and `lvm2` added to that path, and loads `md_mod` and `dm_snapshot` itself, because there is no `modprobe` to do it. No `lvmdbusd` is needed.

**Not covered:** the keys of the tabs of RAID and LVM (the checks of those two use their buses, not the keyboard), and anything on a machine with a real GPU, other kernels, other distributions or NixOS configurations that declare ZFS.
