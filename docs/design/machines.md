# Virtual machines

Decision record for the Machines panel (`sysdeck-machines`), a manager of libvirt/QEMU-KVM virtual machines in the spirit of virt-manager. **Status: proposed 2026-12-18, nothing built; the exceptions below are not in force until the user accepts them** (step 0, no code). The rules in `AGENTS.md` still apply. Not to be confused with the `sysdeck-virtual` panel, which is about virtual **network** interfaces.

## Facts this rests on

- **libvirt is a daemon with its own RPC.** `libvirtd` (or the modular `virtqemud`, `virtnetworkd`, `virtstoraged`) listens on `/run/libvirt/libvirt-sock` (read-write) and `libvirt-sock-ro` for **system** VMs (`qemu:///system`, run as `qemu`/`libvirt-qemu`, root-owned machinery). **Session** VMs (`qemu:///session`) are run by a per-user `libvirtd` started on demand, socket in `$XDG_RUNTIME_DIR/libvirt/`, images in `~/.local/share/libvirt/images`, no privilege at all, user-mode networking (passt/slirp) unless a setuid bridge helper is installed.
- **The libvirt group is root.** Whoever can write to the system socket can define a domain whose disk is `/dev/sda`, whose `<hostdev>` is any PCI device, or whose `<qemu:commandline>` runs any QEMU argument, and `dynamic_ownership` makes libvirtd `chown` the files a domain names. So **no sysdeck process is put in the `libvirt` group**; system access goes through polkit (the daemon's `access_drivers = ["polkit"]`, or the actions of libvirt-dbus below).
- **libvirt-dbus** (LGPL-2.1+, a GLib service of the libvirt project) exposes `org.libvirt.*` on the **system bus** (system connection) and on the **session bus** (session connection), objects for connect, domain, network, storage pool, storage volume, snapshot, interface, node device, secret and nwfilter, with `DomainDefineXML`, `GetXMLDesc`, `Create`, `Shutdown`, `Destroy`, `AttachDevice`, `DetachDevice`, `SetVcpus`, `SetMemory`, `SnapshotCreateXML`, lifecycle signals, and the polkit actions `org.libvirt.api.<object>.<verb>` (fine-grained: `getattr`, `read`, `write`, `start`, `stop`, `save`...). Packaged by Fedora (`libvirt-dbus`) and Debian (`libvirt-dbus`); in nixpkgs there is a package but, as far as known, **no module that enables it**, so our NixOS module would. **To verify on each target before building** (this list is from memory, not from `busctl introspect`): the exact method and action names; whether it offers `OpenConsole`/`OpenGraphics` returning a file descriptor; whether a bulk stats call (`GetAllDomainStats`) exists; whether volume upload is covered (it is not needed for step 1).
- **Rust options.** The `virt` crate binds `libvirt.so` through C FFI (LGPL-3.0 to be re-checked, GPL-3 compatible; `unsafe` in the dependency; needs the libvirt development files at build time and the library at run time). A hand-written client of the RPC (XDR, `remote_protocol.x`) is possible for a subset (about 40 of the 400 procedures, plus the packet framing, auth and events) and is roughly a crate of 2,000 lines and four or five PRs; it must track protocol versions and stays an unpaid maintenance burden. `virsh` is a program that wraps the same API and prints text.
- **Everything libvirt returns is untrusted text**: a domain name, a description and a volume name are chosen by whoever defined the domain (any local user for session VMs, or a guest-influenced agent for some fields).

## Decision

**The Machines panel talks to libvirt-dbus, on the system bus for system VMs and on the session bus for the user's own, through one trait `Hypervisor`.** No new privileged code, no group membership, no capability, no `virsh`. **Fallback** (taken only if the checks of step 1 fail, for example no `OpenConsole`, or libvirt-dbus absent on a target the user cares about): our own bounded client of the RPC socket, **read operations first**, behind the same trait, in its own crate and in its own decision. The `virt` FFI crate is **not** chosen: it puts C `unsafe` of a very large library inside a process that parses hostile XML and guest-chosen text, and `AGENTS.md` allows a dependency's `unsafe` only where recorded; it is rejected unless libvirt-dbus and the own client both fail.

1. **Both connections from the first PR, same API.** Session (`qemu:///session`) is the safe default for a new VM (no polkit, no root, the user's own disks) and is what a first-time user gets; system is listed when the system bus has `org.libvirt` and polkit allows reading. The panel shows which connection each domain belongs to and never mixes them.
2. **No admin service of ours** (decided). polkit questions go to the TUI's agent (`docs/design/authorization.md`); the panel adds no action of its own. If libvirt-dbus is missing the panel says so ("install libvirt-dbus") and the session connection falls back to the fallback client once it exists.
3. **No spawned programs, with one proposed exception** (graphical console, below). No `virsh`, `virt-install`, `qemu-img`, `virt-viewer` or shell; a disk image is made by libvirt itself (`StorageVolCreateXML` with a `<capacity>`), not by `qemu-img`.
4. **The panel depends on the trait, not on D-Bus** (`panels.md`): a fake `Hypervisor` serves the tests.

## The YAML profile: is it risky?

**It is not risky as a format; it is risky as a door.** What is dangerous is raw libvirt XML reaching `DefineXML`, because libvirt XML can name host devices, host files and QEMU arguments. A **closed, typed** YAML schema is safer than XML editing: every field is a type with a range, every device is something we chose to support, and whatever the schema cannot say cannot be asked. So: **yes, with these rules.**

- **Closed schema.** `serde` with `deny_unknown_fields` on every struct and enum; `schema: 1` is required and an unknown version is an error with a clear message; no free-form maps, no `extra` or raw XML field (see "Source of truth").
- **The YAML parser is hostile-input code.** Before parsing: the file is at most 256 KiB, read through a bounded reader. The parser refuses **anchors, aliases, merge keys and tags** (no billion-laughs expansion, no custom types), and nesting deeper than 8. After parsing, counts are bounded: 32 disks, 16 networks, 16 host devices, 16 shared folders, 64 characters per name, 1 KiB per description. The crate is a maintained one, chosen in step 2 by license and audit (`serde_yaml` itself is archived; forks and `saphyr` are candidates), as `AGENTS.md` requires.
- **Newtypes.** `MachineName` (`[A-Za-z0-9_.-]{1,64}`, so it is also a safe file name), `ByteSize` (parsed from `8GiB`, checked against the host), `Vcpus`, `Mac`, `PciAddress`, `UsbId`, `PoolName`, `VolumeName`, `GuestPath`. A raw `String` never reaches the XML writer.
- **No secrets in the file.** A SPICE or VNC password, a disk encryption passphrase and a TPM state key are never written to YAML; they are asked at use or come from the keyring (`keyring.md`) if the user wants. So a profile is safe to share and to commit.
- **Sharing is the point, so a profile is treated as an untrusted download.** Importing it shows a **review screen** (the plan: what will be created, which disks, which host paths and devices, every dangerous option highlighted) before anything is defined; there is no "apply silently" path.

## From YAML to XML

1. Parse and validate the YAML (bounds above), then **cross-checks** that serde cannot do: the sum of vCPUs against the host's, memory against `MemTotal` (a warning, not a refusal), unique MACs and disk ids, a bus valid for the device (`nvme` needs `q35`; `sata` and `virtio` for a CD-ROM; and so on), a UEFI firmware that exists, `secure_boot` implies UEFI and `smm`, `tpm` needs `swtpm` (asked of libvirt through capabilities, not by looking for a file).
2. **A real XML writer** (`quick-xml`'s `Writer`, MIT, to be checked in step 2): elements and attributes are written as events, so names are fixed by our code and every value is escaped by the writer. **No string concatenation or `format!` of XML, ever**; a test greps the crate for it. Element and attribute names never come from the YAML.
3. **Our own limits first, libvirt second.** The XML is built from typed values only, so what is written is already limited. Then `DomainDefineXML` (libvirt validates it against its schema and the host's capabilities; we do not rely on that for security, only as a second net). The XML is also marked with a `<metadata>` element in a `sysdeck` namespace: profile name, `schema`, and the hash of the YAML, so the panel can tell "made by sysdeck from this profile" and offer to compare.
4. **Round trip test: golden files.** For each example profile the XML written is compared byte for byte with a reviewed golden file, and the golden XML is parsed back by the reader into the same typed model.

## Source of truth (the reverse direction)

- **libvirt's XML is the truth for existing machines.** A domain XML holds hundreds of elements the schema will never model, and libvirt itself rewrites it (addresses, aliases, controllers, `<seclabel>`). A YAML export of it is **lossy**, so YAML is **not** a second copy that is edited and written back.
- **YAML is for creation, templates and sharing:** create a VM from a profile; **export** a domain to a profile; **import** a profile (review screen first). Creating from a profile is the only time a whole XML is written.
- **Editing an existing machine never rewrites its XML.** It uses libvirt's own typed calls: `SetVcpus`/`SetMemory` (live or config), `AttachDevice`/`DetachDevice` with **a fragment we generate** for one disk, one network card, one USB device, and `SetAutostart`. What the program does not model is therefore never touched, and nothing is lost.
- **Export reports what it cannot say.** The reader parses the domain XML into a read-only view; every element it did not map is listed by path (`devices/hostdev[2]`, `qemu:commandline`) on the export screen. The export refuses by default when a **dangerous** element is among them, and otherwise writes the profile and says "N elements were not exported"; the user may accept the loss. The reader refuses `<!DOCTYPE>` and entities, and bounds the XML (1 MiB, depth 32, 10,000 elements) before allocating.
- **No passthrough (decided as a recommendation).** An `extra: <xml>` field that carried the unknown parts across would put raw XML back into `DefineXML` and so reopen everything the closed schema closes. The elements below are **refused by the writer and flagged by the reader**, in YAML and in XML alike:
  - the whole `qemu` namespace: `<qemu:commandline>`, `<qemu:arg>`, `<qemu:env>`, `<qemu:capabilities>`, `<qemu:override>`: arbitrary QEMU arguments are arbitrary code on the host;
  - any `<hostdev>` that is not one of the typed host-device kinds of the schema, any `managed='no'`, and `<hostdev type='scsi'|'misc'|'mdev'>`;
  - `<disk type='block'>` of a host device not in a storage pool (`/dev/sda`), and `<disk type='file'>` or `<filesystem>` outside the allowed folders;
  - `<seclabel type='none'>` or `relabel='no'` (it switches off sVirt confinement), `<launchSecurity>`, hooks (a hook is a host script, outside the domain XML, so the program only says that the host has some), `<sysinfo>` with host data, `<memoryBacking>` with `<locked/>` (pinning host RAM) unless in the typed schema;
  - `<interface type='ethernet'>` with a `script` and any `<script path>`; `<serial>` or `<console>` of type `file`, `dev`, `pipe`, `tcp` listening on `0.0.0.0`; `<graphics listen='0.0.0.0'>` unless confirmed.

## Dangerous options and how they are treated

Level **R** is refused always; **C** is confirmed with a screen that names the exact consequence and the object (the user types the machine's name for C+); **W** is applied with a visible warning in the review.

| Option | Why | Level |
| --- | --- | --- |
| `qemu:commandline`, raw XML, unlisted `hostdev` | host-level code and devices (above) | **R** |
| Host PCI passthrough (`vfio-pci`) | the guest gets DMA to the device; the whole **IOMMU group** goes with it (other devices of the group are listed and all must be listed in the profile); a GPU's host display goes dark. libvirt detaches with `managed='yes'`; we never write sysfs or `driver_override` | **C+** |
| Host USB passthrough (`vendor:product`, or bus and device) | the device disappears from the host; a keyboard, a mouse or the boot disk can lock the user out. Matched by vendor, product **and serial** when it gives one | **C** |
| USB redirection (SPICE `usbredir`) | per-device, chosen in the viewer; allowed with a count of 0-4 channels | **W** |
| Disk path outside a storage pool or the allowed folders | libvirtd opens the path and `dynamic_ownership` re-labels (chowns) it; a path under `$HOME` or `/etc` changes who owns a file there. Allowed folders: the pool targets, the image folder of the connection, folders in `config.toml` `[machines] allowed_paths`; the path is canonicalized, a symlink out of the folder is refused | **C** |
| `/dev/...` block device as a disk | writes to a host disk | **R** (use a pool volume) |
| virtiofs shared folder, or any `<filesystem>` | gives the guest read (and write) over a host tree; read-only is the default; `/`, `/etc`, `/home`, `/root`, `/var` and the user's home itself are refused as sources, only a subfolder | **C** |
| Disk `cache='unsafe'`, `io='...'` oddities | acknowledged writes can be lost after a host crash | **C** |
| `cache='writeback'` | the same risk, smaller | **W** |
| Hugepages and locked memory | reserves host memory that others cannot use; fails to start if not preallocated; sizes checked against `HugePages_Free` | **W**, **C** over half the host's RAM |
| Memory and vCPU over the host's | starves the host | **W** |
| Graphics listening on a TCP address | the console is open to the network (SPICE/VNC password in plain protocol); default is a **unix socket** or `127.0.0.1` | **C** for non-loopback |
| `<interface type='bridge'>`/`direct` (macvtap) to a host NIC | puts the guest on a real LAN, bypasses the host firewall | **C** |
| Autostart | starts the VM at every boot (uses memory, may start a passthrough VM on a machine that needs the device) | **W** |
| Delete a VM with its disks, force off | data loss | **C** (names the disks and their sizes read at that moment) |
| Revert a snapshot, delete a snapshot | state after the snapshot is lost | **C** |

**Anti-TOCTOU.** Every changing action pins its target when confirmed: **domain uuid** plus the **SHA-256 of the inactive XML** (`GetXMLDesc` with `VIR_DOMAIN_XML_INACTIVE`, never `SECURE`, so no VNC password enters our memory or logs) plus, for lifecycle actions, the state. Right before acting the panel re-reads them and aborts, saying why, if the uuid differs (the domain was undefined and re-defined under the same name), the XML changed (somebody else edited it), or the state is not the one confirmed. Snapshot actions pin the snapshot name and its `creationTime`; volume actions pin pool, volume key and size. A host device (PCI, USB) is pinned by its address **and** ids and re-read from udev right before the attach; the IOMMU group is re-read as well.

## Scope

**Built, in this order of value:**

- **List and states:** domains of the session and system connections (`running`, `paused`, `shut off`, `crashed`, `pmsuspended`, `blocked`), vCPUs, memory, autostart, persistent or transient, the connection, the uuid; a detail page read from the XML view (disks, networks, devices, boot order), shown with every text sanitized (the function of `sysdeck-ipp` is the model; one shared `sanitize` crate is a question below).
- **Lifecycle:** start, shut down (ACPI, with a timeout and a "force off" that is a second, confirmed action), force off, reboot, suspend (pause), resume, autostart on/off.
- **Create from a YAML profile** with an ISO, plus a short **wizard** that writes the YAML (so the wizard and the profile are the same code path); presets (`windows11`, `linux`, `linux-efi`); "new disk" is a pool volume made by libvirt.
- **Edit hardware** through typed calls: add and remove a disk, a NIC, a USB device, a CD-ROM (change media); vCPU count and memory live or for the next boot (`live` and `config` flags, shown, and "needs power-off" said when it does); boot order.
- **Snapshots:** list as a tree, create, revert, delete, for **internal qcow2** snapshots and the metadata libvirt keeps (disk-only or with memory for a running VM). Relation with host snapshots (LVM, ZFS, Btrfs): they are **different layers**; a host snapshot of the image's volume of a running VM is only crash-consistent unless the guest agent freezes the file system (`Domain.FSFreeze`, `qemu-guest-agent`). The future backup module (which snapshots the volume under the pool) will use libvirt's `FSFreeze`/`FSThaw` pair; **not built here**, and no code of this panel touches `sysdeck-zfsd` or the volumes module.
- **Storage pools and volumes:** list, state, capacity and allocation; create a volume (size bounded), delete one (pinned, confirmed), upload of an ISO is a **path in a pool** or the pick mode of Files (like the PPD of `printing.md`) turned into a pool volume by libvirt only if it can without opening the file as root; otherwise the user puts the ISO in the pool folder. Defining a new pool (a directory, a LVM or ZFS-backed pool) is **not** built in step 1.
- **Virtual networks of libvirt:** list, start, stop, autostart, show DHCP leases and the bridge; define the default NAT network from a template. Editing firewall rules of libvirt's networks is **not** built (the Firewall panel owns nftables/firewalld).
- **Consoles:** the serial console in the Terminal panel (a stream pty, see below), and the graphical one by hand-off (below).
- **Performance:** CPU, memory (balloon), disk and network per domain from libvirt's bulk stats (`cpu.time`, `balloon.current`, `block.*.rd/wr.bytes`, `net.*.rx/tx.bytes`), sampled every 2 s only while the panel is shown (`Outbox::rest`), rates computed from counters, a ring buffer of 120 samples in memory, no file.
- **Clone** (a new uuid, new MAC, copies of the disks through a pool volume clone), and **import/export** of YAML.

**Not built:** live migration, save to file and restore (`save`), managed save beyond what libvirt does by itself on host shutdown, memory dump and core dump, device hot-plug of PCI passthrough (offline only), nested virtualization settings, NUMA pinning, CPU pinning, iothreads, QEMU monitor access (`qemu-monitor-command` is the same door as `qemu:commandline`: never), `virsh`, remote hosts (`qemu+ssh://`, TLS), Xen/LXC/VirtualBox, VM display drawn by sysdeck itself in step 1, nwfilter, secrets objects, PCI hot-plug, a driver ISO download (virtio-win), creating pools, and cloud-init generation.

### Graphical console: hand-off, not a viewer (recommended)

Drawing SPICE (channels, compression, USB redirection, clipboard, audio, GL) is a project of its own; VNC alone is smaller (RFB with raw, Tight and ZRLE) but gives neither clipboard nor USB nor audio. **Recommended: do not draw it.** The panel shows how to connect (a SPICE unix socket or `127.0.0.1` port from the XML) and offers **"open in viewer"**, which asks the desktop launcher (`sysdeck-window`'s launcher, `desktop.md`) to start `remote-viewer` or `virt-viewer` with a **fixed argv**: `spice+unix:///path` or `spice://127.0.0.1:PORT`, built from validated parts (a socket path under the connection's runtime folder, a port 1-65535), never through a shell and never with a password on the command line. This is **an exception to "no spawned program"**, limited to those two programs and that argv; it needs the user's acceptance. A viewer of our own (VNC first, then maybe SPICE) is a possible later step and its own record, not a promise.

### Serial console

Through the transport, as a stream: libvirt-dbus's `OpenConsole` (an fd) if step 1 confirms it, otherwise the fallback client's stream; shown in the Terminal panel as a tab whose child is an fd, not a spawned `virsh console`. A `unix` serial socket is **not** used for system VMs (the socket is owned by `qemu`, and no sysdeck process joins that user). Escape sequences from the guest are not forwarded to the host terminal (`terminal.md`): the console goes through the same filter as any untrusted stream.

## Security rules

- **Untrusted input.** Domain XML, names, descriptions, volume names, snapshot descriptions, guest-agent replies, stats. Bounds before allocating: XML 1 MiB, 500 domains, 200 volumes per pool, 100 snapshots per domain, 1 KiB per text, console chunks 64 KiB, YAML 256 KiB. Control characters, ESC, bidi and zero-width characters go through one `sanitize` before display or journal. A malformed reply is an `Err`, never a panic.
- **polkit (with libvirt-dbus):** read actions for the list and the details (`org.libvirt.api.domain.getattr`, `.read`), `start`, `stop`, `write` (define, attach, set vcpus, set memory), `snapshot`, `delete`, `network.*`, `storage-pool.*`, `storage-vol.*`; the exact ids and defaults are listed at step 1 from the installed policy files and written here. The session connection has no polkit at all.
- **Least privilege.** Nothing of ours is root or holds a capability; no group is added to the user. The user is told, once, if they are in the `libvirt` group ("this makes this program able to act as root; sysdeck does not need it").
- **Confinement is libvirt's** (sVirt: SELinux or AppArmor, cgroups, namespaces). The panel reads and shows it (a domain with `seclabel type='none'` is flagged, never created).
- **Names are keys, not trust.** A domain is addressed by uuid (a 16-byte value), never by a name taken from text, in every call after the list.
- **Not running or not installed.** No `org.libvirt` on the bus: one translated message, "libvirt-dbus is not installed" or "libvirtd is not running", and no table. The panel does not start units; the Services panel does. A refused action marks that action only.
- **Journal.** The program keeps no log of its own; libvirt and polkit log.

## Where a user service, a bar indicator and polkit fit

- A **user service** `sysdeck-machinesd` is useful only for what must watch while the TUI is closed: the count of running machines for the bar (like `sysdeck-printingd`), a notification when a machine **crashes** or stops by itself, and (later) the stats sampler. It follows the same pattern (`owners`, `confine`, contract in `sysdeck-core`, state in memory), subscribes to lifecycle **signals** of libvirt-dbus as a trigger and re-reads on each (a signal is never state). **Not built in the first steps**; the panel polls without it.
- **Bar indicator:** an icon with the number of running machines, a distinct state when one has **crashed** or is **paused** by an I/O error (`reason`), left click opens the panel, right click a menu with the machines and start/stop (the actions go through the panel's backend with the pin, never from a signal). Hidden when libvirt is absent or no machine exists.
- polkit is asked by the **agent of the TUI**; the bar menu and `sysdeck-polkit` (the password window) cover the desktop.

## Layout

- `crates/sysdeck-machine-spec`: the YAML schema, newtypes, bounds, cross-checks, presets. No D-Bus, no XML, no graphics, `forbid(unsafe_code)`. Files under 300 lines (`schema` split by device kind).
- `crates/sysdeck-machine-xml`: the XML **writer** (spec to domain XML, fragments for attach/detach), the XML **reader** (domain XML to a read-only view, the list of unmapped elements, the hash of the inactive XML), the refusals. No D-Bus. Depends on `quick-xml` and `sha2` after their check.
- `crates/sysdeck-libvirt`: the trait `Hypervisor` (domains, networks, pools, volumes, snapshots, stats, console), the libvirt-dbus implementation (`zbus` proxies; a foreign interface, so no contract in `sysdeck-core`), and the in-memory fake.
- `crates/sysdeck-machines`: the panel (`pub fn panel()`), own `locales/` (en-US and es-ES, same keys), review screen, wizard, dangerous-action screens, pinning.
- `crates/sysdeck-machine-paths`: the storage policy (paths, images, backing chains from libvirt's answer) on a `Filesystem` trait; a library, not a process.
- Later: `crates/sysdeck-machinesd` (user service, contract in `sysdeck-core`), a bar indicator in `sysdeck-bar`, and the fallback client `sysdeck-libvirt-rpc` only if needed.
- Shell: optional dependency and feature `machines`, one line in `registry.rs`, shortcuts, an icon (`icon-font.md`).

## An example profile

```yaml
schema: 1
name: win11-dev
description: Windows 11 development machine
uuid: 5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11   # optional; generated if missing
connection: session                          # session | system
machine: q35
firmware:
  type: uefi
  secure_boot: true
  tpm: { model: crb, version: "2.0" }        # needs swtpm on the host
cpu:
  mode: host-passthrough                     # host-passthrough | host-model | named
  sockets: 1
  cores: 4
  threads: 2
memory:
  size: 8GiB
  balloon: true
os_preset: windows11                         # clock and Hyper-V enlightenments, nothing else
disks:
  - id: system
    source: { new: { pool: default, format: qcow2, size: 80GiB } }
    bus: virtio                              # virtio | sata | scsi | nvme
    cache: none                              # none | writethrough | writeback | directsync | unsafe (confirm)
    discard: unmap
  - id: install
    cdrom: true
    source: { volume: { pool: isos, name: Win11_24H2.iso } }
    bus: sata
  - id: drivers
    cdrom: true
    source: { volume: { pool: isos, name: virtio-win.iso } }
    bus: sata
networks:
  - { type: nat, network: default, model: virtio }    # mac: auto
graphics: { type: spice, listen: socket, gl: false }  # socket | local; vnc as the second kind
video: { model: virtio }
sound: { model: ich9 }
usb_redirect: 2
channels: { guest_agent: true, clipboard: false }   # clipboard is opt-in per machine
shared_folders: []                           # - { tag: share, host_path: ~/vmshare, read_only: true }  (confirm)
host_devices: []                             # - { pci: "0000:03:00.0", also: ["0000:03:00.1"] }        (confirm)
boot: [cdrom, disk]
autostart: false
```

The second GPU the user keeps for VMs with `vfio` is a `host_devices` entry: the profile lists **every function of the IOMMU group**, and the review screen shows the group read from `/sys/kernel/iommu_groups` (read only) and refuses the profile if a member is missing or is the host's boot GPU. Binding the card to `vfio-pci` at boot (`vfio-pci.ids=`, `modprobe` options) is a kernel setting and belongs to the Boot module (`kernel-and-boot.md`), not here; libvirt's `managed='yes'` does the rebinding at start.

## The transport, with the effort of each (the central question)

| Option | `unsafe` | Effort | Risk | Verdict |
| --- | --- | --- | --- | --- |
| libvirt-dbus | none of ours | smallest: `zbus` proxies, about 1 PR for reads | availability: packaged on Fedora and Debian, no known NixOS module, not on every distro; some calls (console fd, stats) unverified | **first choice**, after the matrix check below |
| Own safe-Rust client of the RPC socket (XDR) | none | about 2,000 lines, 4-5 PRs for about 40 procedures, plus fuzzing of the packet decoder; follows protocol versions | maintenance; polkit auth on the socket goes through the daemon (peer credentials) so it works the same | **fallback**, and the better one if libvirt-dbus is missing somewhere |
| `virt` FFI crate in-process | the dependency's, large C | smallest after libvirt-dbus | C parser of hostile XML and guest text inside the TUI | rejected |
| Isolated FFI helper (own process, one audited and fuzzed boundary, no network, no capability) | in the helper only, needs a record of its own | 2-3 PRs plus an IPC protocol of ours | a second protocol to keep, still C | only if both options above fail |

## Outside advice, evaluated (2026-12-18; advice, not a decision)

**1. Zero `unsafe`.** *Accepted.* Same choice as above: libvirt-dbus, then our own safe client, FFI only isolated and last. *Adapted:* the **matrix check is now step 1's exit condition**: for each distribution in `packaging.md` (NixOS, Fedora, Debian/Ubuntu, Arch, and the fifth the user names) record by `busctl introspect` whether libvirt-dbus is packaged, enabled by its units and has the calls we need; **if two of the five lack it, the own client is promoted from fallback to first choice.** *Rejected:* **QMP.** The QEMU monitor is a per-VM socket owned by `qemu`, has no polkit, no definition of domains and is the same door as `qemu-monitor-command` and `qemu:commandline` (arbitrary host-affecting commands); libvirt owns it and so must we leave it alone. Business logic, XML and path policy stay in safe Rust, `forbid(unsafe_code)`, and the workspace lints `unwrap_used`, `expect_used` and `panic` to deny in these crates (a test of the lint list).

**2. Hardened subservices.**
- `vm-control` (a privileged service for `qemu:///system`, VFIO, bridges): *rejected.* `libvirtd` already is the privileged daemon, with polkit, ACLs, sVirt and cgroups; a root service of ours in front of it would only **duplicate that and add a second root-equivalent surface** that has to hold a capability to do what libvirt already does with `managed='yes'` (detach, reattach, bridge setup). libvirt-dbus is already the least-privilege hop, with a per-action polkit policy. The decision "no admin service of ours" stands, and a unit that gains `CAP_SYS_ADMIN` or `CAP_NET_ADMIN` for convenience is exactly what `AGENTS.md` forbids. sysdeck never writes `driver_override` or `/sys/bus/pci`.
- `vm-session-broker`: *rejected.* Session libvirt is unprivileged and the user's own; a broker between the TUI and it adds a hop and no boundary.
- `vm-storage-guard`: *adapted into a library module, not a process* (a process would add no boundary: it would hold the same rights as the panel). A small safe crate `sysdeck-machine-paths` (on a `Filesystem` trait, like `sysdeck-files`) validates every path and image **before it is put in a profile or fragment**: canonicalization, no `..`, no symlink leaving the allowed folder, `O_NOFOLLOW` opens for ISOs, regular files only, size and extension checks. **Backing-file chains are validated from libvirt's own answer** (the nested `<backingStore>` of the domain XML, and the volume XML of the pool), not by parsing qcow2 headers ourselves: each link must be a pool volume or inside an allowed folder, depth at most 8, no loop, none writable except the top. *Honest limit:* libvirt opens the files itself later, so our check is a policy and a warning, not a lock; the real defences are creating disks as **pool volumes** (libvirt makes them, no path chosen by anyone), sVirt labels, and re-checking at the pin right before the action.
- `vm-viewer-sandbox`: *accepted, adapted.* The viewer hand-off is already a separate process with no libvirt access. It is started as a **transient user unit through systemd's D-Bus** (not `systemd-run`, no shell): `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome=read-only` except what the viewer needs, `PrivateTmp`, `RestrictAddressFamilies=AF_UNIX AF_INET` limited to the one socket or `127.0.0.1` port (`IPAddressAllow`), `SystemCallFilter=@system-service`, `RestrictNamespaces`, no access to the session bus services of sysdeck (`sysdeck-owners` already refuses it). The **clipboard** is a setting **per machine, off by default, in the profile** (`channels.clipboard: false`; the example above is changed), written as libvirt's `<clipboard copypaste='no'>` and `<filetransfer enable='no'/>`; it cannot be turned on for a profile with `host_devices` without the **C** confirmation, and the review screen says so. SPICE's agent clipboard is **bidirectional** and cannot be made one-way by libvirt, so the record says "on or off", not "guest to host only"; size bounds are the viewer's, not ours, and are stated as such. It fits `clipboard.md`: nothing reads the history unless the user uses it, and `sysdeck-clipboardd` records only what reaches the host clipboard through the viewer; whether guest-originated text enters that history is an open question.

**3. VFIO and GPU passthrough.** *Accepted, with two adaptations.* Already: **C+** confirmation, the whole IOMMU group listed and required. Added: the group is **refused** if it contains the host's boot GPU (`boot_vga`), the controller of a mounted file system (root, `/boot`, any pool in use), the NIC that carries the default route, or a device bound to a driver the host is actively using; PCIe root ports and bridges of the group (ACS) are shown, not counted as critical. *Adapted: "clean-restore hook if the boot fails".* A hook is exactly what the record refuses (libvirt hooks are host scripts). Instead: (a) a profile with passthrough **cannot enable autostart** without **C+** (it would grab the device at boot); (b) libvirt's `managed='yes'` reattaches the host driver when the domain stops, and the panel offers **"give the device back to the host"** (libvirt's `NodeDeviceReAttach`, to be verified in libvirt-dbus) with the device pinned; (c) the case that really breaks a boot, binding the only GPU to `vfio-pci` **from the kernel command line**, belongs to the Boot module and is handled there by writing a **separate boot entry** and leaving the normal one as the default (`kernel-and-boot.md`), which is a restore path that needs no hook.

**The user's own notes, checked.** (a) libvirtd is the privileged daemon and does polkit itself: *true*, confirmed above; no privileged service. (b) `managed='yes'` detaches and reattaches PCI devices: *true*, so sysdeck writes no sysfs. (c) Storage guard as a library: *true* (above). (d) The viewer sandbox fits `clipboard.md`: *true*. (e) KubeVirt and Cloud Hypervisor are not the target: *agreed*, the target is virt-manager parity on libvirt/QEMU-KVM; they are out of scope and not in the schema.

## Build steps

1. This record accepted by the user, plus the checks of libvirt-dbus on NixOS, Fedora and Debian (`busctl introspect` of both buses, the polkit action list, `OpenConsole`, bulk stats) and of the licenses of the dependencies.
2. `sysdeck-machine-spec`: schema, newtypes, bounds, hostile-YAML tests, one example per feature; the YAML parser chosen.
3. `sysdeck-machine-xml`: the writer with golden files and the reader with the list of unmapped elements and refusals; hostile-XML tests.
4. `sysdeck-libvirt`: the trait, the fake, the libvirt-dbus implementation: read operations (list, XML, stats) against a fake service on a private bus.
5. `sysdeck-machines` panel, read-only: list, state, detail, "not installed" screens, sanitizing; both connections.
6. Lifecycle actions with pinning (start, shut down, force off, reboot, pause, resume, autostart).
7. Create from a profile and the wizard, with the review screen and the dangerous-option levels; pools and volumes (list, new volume, delete).
8. Edit hardware (disks, NICs, USB, vCPU, memory, boot order, CD-ROM media).
9. Snapshots; virtual networks.
10. Performance graphs; serial console in the Terminal; graphical hand-off (if accepted).
11. Export to YAML and the unmapped-elements screen; clone.
12. Host devices (USB, then PCI with the IOMMU-group check), shared folders.
13. `sysdeck-machinesd`, bar indicator and notifications.
14. NixOS module (`virtualisation.libvirtd`, libvirt-dbus, swtpm, OVMF) and packaging notes, reviewed before use.

## Tests

- **Unit:** every bound at the limit and one over it (YAML size, depth, counts, name, sizes); anchors, aliases, merge keys and tags refused; unknown fields refused per struct; `schema: 2` refused; newtypes (names with `/`, `..`, newline, `<`, `&`, `"`, NUL, a 65-character name, MAC forms, PCI and USB ids, `8 GiB` vs `8GiB`, overflow of `ByteSize`); every refusal of "Source of truth" has a test in both directions (writer cannot produce it, reader flags it); pinning logic; state mapping; the cross-checks; path validation (symlink out, `..`, relative, `/dev/sda`, `$HOME`).
- **Round trip and golden files:** each example profile -> XML equals the reviewed golden file; XML -> view equals the typed model; the hash of the inactive XML is stable across runs. **Hostile values** in every string field (`</name><qemu:commandline>`, `"`, `'`, `]]>`, `&amp;`, entity bombs, NUL, bidi, 1 MiB) come out escaped as text, produce no element or attribute that was not written by our code, and the result parses; a test greps the XML crates for `format!`/`push_str` building markup.
- **Hostile XML in the reader:** `<!DOCTYPE>`, external entities, depth 10,000, 10 MiB, an attribute with a NUL, an unterminated element, a huge number of devices: `Err`, never a panic or an allocation of the declared size.
- **Integration:** a fake `org.libvirt` service on a private bus (`sysdeck-testutil`) with canned and hostile replies, recording every call: a changed uuid or hash aborts **before** any call; a polkit denial is shown; a refused element never reaches `DomainDefineXML`; the fake receives exactly the fragment for one disk and no other device; both connections at once; the "not installed" and "not running" screens through fake backends.
- **Mutation:** `cargo mutants --test-workspace false -p sysdeck-machine-spec -p sysdeck-machine-xml -p sysdeck-libvirt -p sysdeck-machines` (TMPDIR on disk); survivors in bounds, refusals and pinning are failures.
- **Types:** `forbid(unsafe_code)` in every crate; newtypes above; en-US/es-ES keys test.
- **Not testable here:** a real libvirt with KVM, a passthrough card, swtpm and OVMF, a Windows guest; checked by hand on hardware before release, in a session connection first.

## Open questions for the user

1. **Transport:** libvirt-dbus first, with our own bounded RPC client as the fallback and the `virt` FFI crate rejected. Accepted? (Its `unsafe` would be a dependency's, but C and large.)
2. **System and session VMs from the first PR,** or session only until the polkit actions are verified?
3. **Graphical console by hand-off to `remote-viewer`/`virt-viewer`** with a fixed argv (an exception to "no spawned program"), a viewer of our own later, or no console at all at first?
4. **No `extra` passthrough and no `qemu:` namespace, ever.** Accepted, even though some machines cannot then be exported or recreated from YAML?
5. **Host PCI and USB passthrough in the first version of the schema,** or after step 12 as planned (the VM with the AMD card then arrives late)?
6. **Allowed folders for disks and shared folders:** the pool targets and the connection's image folder by default, more only in `config.toml`. Is a shared folder of `$HOME` subfolders acceptable at **C** level?
7. **YAML or something simpler for the profile?** YAML is what was asked; TOML is already the format of `config.toml` and has no anchors or tags to forbid. Decide before step 2.
8. **User service and bar indicator:** build them (step 13), or leave them out as for most panels?
9. **Where the profiles live:** `~/.config/sysdeck/machines/*.yaml` (one folder, listed in the panel), or only imported and exported by path with the Files pick mode?
10. **Presets:** only `windows11` and `linux`, or also the virtio-win ISO attached for the first install (the user supplies the ISO, we never download it)?
