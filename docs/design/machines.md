# Virtual machines

Decision record for the Machines panel (`sysdeck-machines`), a manager of libvirt/QEMU-KVM virtual machines in the spirit of virt-manager. **Status: decided with the user 2026-12-18 (see "Decisions" at the end); transport decided (Decision 13); steps 1 and 2 built, see "Built / Verified"**. The rules in `AGENTS.md` still apply. Not to be confused with the `sysdeck-virtual` panel, which is about virtual **network** interfaces.

## Facts this rests on

- **libvirt is a daemon with its own RPC.** `libvirtd` (or the modular `virtqemud`, `virtnetworkd`, `virtstoraged`) listens on `/run/libvirt/libvirt-sock` (read-write) and `libvirt-sock-ro` for **system** VMs (`qemu:///system`, run as `qemu`/`libvirt-qemu`, root-owned machinery). **Session** VMs (`qemu:///session`) are run by a per-user `libvirtd` started on demand, socket in `$XDG_RUNTIME_DIR/libvirt/`, images in `~/.local/share/libvirt/images`, no privilege at all, user-mode networking (passt/slirp) unless a setuid bridge helper is installed.
- **The libvirt group is root.** Whoever can write to the system socket can define a domain whose disk is `/dev/sda`, whose `<hostdev>` is any PCI device, or whose `<qemu:commandline>` runs any QEMU argument, and `dynamic_ownership` makes libvirtd `chown` the files a domain names. So **no sysdeck process is put in the `libvirt` group**; system access goes through polkit on the daemon's own socket (`access_drivers = ["polkit"]`, judged per user through our RPC client; see Decision 17). libvirt-dbus is gated by the bus policy, not by per-user polkit.
- **libvirt-dbus** (LGPL-2.1+, a GLib service of the libvirt project) exposes `org.libvirt.*` on the **system bus** (system connection) and on the **session bus** (session connection), objects for connect, domain, network, storage pool, storage volume, snapshot, interface, node device, secret and nwfilter, with `DomainDefineXML`, `GetXMLDesc`, `Create`, `Shutdown`, `Destroy`, `AttachDevice`, `DetachDevice`, `SetVcpus`, `SetMemory`, `SnapshotCreateXML`, lifecycle signals, and the polkit actions `org.libvirt.api.<object>.<verb>` (fine-grained: `getattr`, `read`, `write`, `start`, `stop`, `save`...). Packaged by Fedora (`libvirt-dbus`) and Debian (`libvirt-dbus`); in nixpkgs there is a package but, as far as known, **no module that enables it**, so our NixOS module would. **To verify on each target before building** (this list is from memory, not from `busctl introspect`): the exact method and action names; whether it offers `OpenConsole`/`OpenGraphics` returning a file descriptor; whether a bulk stats call (`GetAllDomainStats`) exists; whether volume upload is covered (it is not needed for step 1).
- **Rust options.** The `virt` crate binds `libvirt.so` through C FFI (LGPL-3.0 to be re-checked, GPL-3 compatible; `unsafe` in the dependency; needs the libvirt development files at build time and the library at run time). A hand-written client of the RPC (XDR, `remote_protocol.x`) is possible for a subset (about 40 of the 400 procedures, plus the packet framing, auth and events) and is roughly a crate of 2,000 lines and four or five PRs; it must track protocol versions and stays an unpaid maintenance burden. `virsh` is a program that wraps the same API and prints text.
- **Everything libvirt returns is untrusted text**: a domain name, a description and a volume name are chosen by whoever defined the domain (any local user for session VMs, or a guest-influenced agent for some fields).

## Decision

**The Machines panel talks to libvirt-dbus, through one trait `Hypervisor`, with a second implementation of the same trait, our own safe-Rust client of libvirt's RPC socket, that is part of the design from the start** (decided). No new privileged code, no group membership, no capability, no `virsh`. The `virt` FFI crate is **not** chosen: it puts C `unsafe` of a very large library inside a process that parses hostile XML and guest-chosen text; it is rejected.

1. **Two implementations, one contract.** `sysdeck-libvirt` holds the trait, the bounded types and the **contract test-suite**; `sysdeck-libvirt-dbus` (zbus proxies) and `sysdeck-libvirt-rpc` (framing, XDR codec for the subset of about 40 procedures, auth, events, over the unix socket; no `unsafe`, fuzzed decoder) each implement it. **The same suite (`Hypervisor` contract tests) and the same mutation run cover both**, against a fake `org.libvirt` service and a fake RPC server on private sockets. The shell picks one at start: libvirt-dbus when `org.libvirt` is on the bus, otherwise the RPC client; a setting in `config.toml` forces one. The RPC client is built after libvirt-dbus in the order of the steps, but its crate, interface and tests are defined now so that neither can drift.
2. **Session first.** The first PR covers **`qemu:///session` only** (no polkit, no root, the user's own disks). `qemu:///system` comes in a **later PR**, after the polkit actions are verified on the five distributions (see "polkit actions are verified, not trusted"). The panel shows which connection each domain belongs to and never mixes them.
3. **No admin service of ours** (decided; no `vm-control` and no broker). polkit questions go to the TUI's agent (`docs/design/authorization.md`); the panel adds no action of its own. If neither libvirt-dbus nor the socket is there the panel says so.
4. **No spawned programs, with one exception** (graphical console, below, decided). No `virsh`, `virt-install`, `qemu-img`, `virt-viewer` or shell; a disk image is made by libvirt itself (`StorageVolCreateXML` with a `<capacity>`), not by `qemu-img`.
5. **The panel depends on the trait, not on D-Bus** (`panels.md`): a fake `Hypervisor` serves its tests.

### polkit actions are verified, not trusted

The authorization contract of `qemu:///system` is **tested, not assumed from the defaults of the daemon**: a table in `sysdeck-libvirt` lists, for every operation the panel can call, the polkit action it must ask (`org.libvirt.api.domain.start`, ...). A test in CI reads the installed `.policy` files and checks that every listed action exists and has a stricter default than "yes" for every changing operation; a VM test per distribution (NixOS, Fedora, Debian/Ubuntu, Arch and the fifth the user names) runs the operation **through the RPC client** (`sysdeck-libvirt-rpc`) as an unprivileged user with a polkit agent answering **deny** and asserts that nothing changes, then **allow** and asserts that it does (these tests do not apply to libvirt-dbus, which does not carry the caller's identity). A new procedure of the RPC client with no row in the table fails the build. This is the gate for the system PR.

## The TOML profile: is it risky?

**The format is TOML, not YAML** (decided): it is the format of `config.toml`, the workspace already depends on a TOML crate, and it has **no anchors, aliases, merge keys or custom tags** to forbid. **It is not risky as a format; it is risky as a door.** What is dangerous is raw libvirt XML reaching `DefineXML`, because libvirt XML can name host devices, host files and QEMU arguments. A **closed, typed** TOML schema is safer than XML editing: every field is a type with a range, every device is something we chose to support, and whatever the schema cannot say cannot be asked. So: **yes, with these rules.**

- **Closed schema.** `serde` with `deny_unknown_fields` on every struct and enum; `schema = 1` is required and an unknown version is an error with a clear message; no free-form maps, no `extra` or raw XML field (see "Source of truth").
- **The TOML parser is hostile-input code.** Before parsing: the file is at most 256 KiB, read through a bounded reader and valid UTF-8 with no NUL. Date-time values are refused (the schema has none) and nesting deeper than 8 is an error. After parsing, counts are bounded: 32 disks, 16 networks, 16 host devices, 16 shared folders, 64 characters per name, 1 KiB per description. The crate is the `toml` crate the workspace already uses (MIT or Apache-2.0, license re-checked in step 2 as `AGENTS.md` requires).
- **Newtypes.** `MachineName` (`[A-Za-z0-9_.-]{1,64}`, so it is also a safe file name), `ByteSize` (parsed from `8GiB`, checked against the host), `Vcpus`, `Mac`, `PciAddress`, `UsbId`, `PoolName`, `VolumeName`, `GuestPath`. A raw `String` never reaches the XML writer.
- **No secrets in the file.** A SPICE or VNC password, a disk encryption passphrase and a TPM state key are never written to TOML; they are asked at use or come from the keyring (`keyring.md`) if the user wants. So a profile is safe to share and to commit.
- **Sharing is the point, so a profile is treated as an untrusted download.** Importing it shows a **review screen** (the plan: what will be created, which disks, which host paths and devices, every dangerous option highlighted) before anything is defined; there is no "apply silently" path.

## From TOML to XML

1. Parse and validate the TOML (bounds above), then **cross-checks** that serde cannot do: the sum of vCPUs against the host's, memory against `MemTotal` (a warning, not a refusal), unique MACs and disk ids, a bus valid for the device (`nvme` is refused (Decision 14); `sata` and `virtio` for a CD-ROM; and so on), a UEFI firmware that exists, `secure_boot` implies UEFI and `smm`, `tpm` needs `swtpm` (asked of libvirt through capabilities, not by looking for a file).
2. **A real XML writer** (`quick-xml`'s `Writer`, MIT, to be checked in step 2): elements and attributes are written as events, so names are fixed by our code and every value is escaped by the writer. **No string concatenation or `format!` of XML, ever**; a test greps the crate for it. Element and attribute names never come from the TOML.
3. **Our own limits first, libvirt second.** The XML is built from typed values only, so what is written is already limited. Then `DomainDefineXML` (libvirt validates it against its schema and the host's capabilities; we do not rely on that for security, only as a second net). The XML is also marked with a `<metadata>` element in a `sysdeck` namespace: profile name, `schema`, and the hash of the TOML, so the panel can tell "made by sysdeck from this profile" and offer to compare.
4. **Round trip test: golden files.** For each example profile the XML written is compared byte for byte with a reviewed golden file, and the golden XML is parsed back by the reader into the same typed model.

## Source of truth (the reverse direction)

- **libvirt's XML is the truth for existing machines.** A domain XML holds hundreds of elements the schema will never model, and libvirt itself rewrites it (addresses, aliases, controllers, `<seclabel>`). A TOML export of it is **lossy**, so TOML is **not** a second copy that is edited and written back.
- **TOML is for creation, templates and sharing:** create a VM from a profile; **export** a domain to a profile; **import** a profile (review screen first). Creating from a profile is the only time a whole XML is written.
- **Editing an existing machine never rewrites its XML.** It uses libvirt's own typed calls: `SetVcpus`/`SetMemory` (live or config), `AttachDevice`/`DetachDevice` with **a fragment we generate** for one disk, one network card, one USB device, and `SetAutostart`. What the program does not model is therefore never touched, and nothing is lost.
- **Export reports what it cannot say.** The reader parses the domain XML into a read-only view; every element it did not map is listed by path (`devices/hostdev[2]`, `qemu:commandline`) on the export screen. The export refuses by default when a **dangerous** element is among them, and otherwise writes the profile and says "N elements were not exported"; the user may accept the loss. The reader refuses `<!DOCTYPE>` and entities, and bounds the XML (1 MiB, depth 32, 10,000 elements) before allocating.
- **No free XML and no `qemu:` namespace, ever (decided).** A machine that carries them is shown in the list as **locked / not exportable**: it can be started, stopped and looked at, but the panel offers no edit, export or clone of it, and says which elements lock it. An `extra: <xml>` field that carried the unknown parts across would put raw XML back into `DefineXML` and so reopen everything the closed schema closes. The elements below are **refused by the writer and flagged by the reader** (a machine with any of them is locked), in TOML and in XML alike:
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
| Disk path outside a storage pool or the allowed folders | libvirtd opens the path and `dynamic_ownership` re-labels (chowns) it; a path under `$HOME` or `/etc` changes who owns a file there. The **explicit canonical allow-list** is: the pool targets, the image folder of the connection, and the folders `config.toml` adds under `[machines] allowed_paths`; nothing else, see "The storage guard" | **R** outside the list, **C** for a folder the user just added |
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

- **List and states:** domains of the session connection first, then the system one (later PR) (`running`, `paused`, `shut off`, `crashed`, `pmsuspended`, `blocked`), vCPUs, memory, autostart, persistent or transient, the connection, the uuid; a detail page read from the XML view (disks, networks, devices, boot order), shown with every text sanitized (the function of `sysdeck-ipp` is the model; whether it moves to one shared `sanitize` crate is decided when a second user of it appears).
- **Lifecycle:** start, shut down (ACPI, with a timeout and a "force off" that is a second, confirmed action), force off, reboot, suspend (pause), resume, autostart on/off.
- **Create from a TOML profile** with an ISO, plus a short **wizard** that writes the TOML (so the wizard and the profile are the same code path); **templates `windows11` and `linux`**, both with the virtio-win ISO attached for Windows' first install; "new disk" is a pool volume made by libvirt. **The ISO is supplied by the user and verified, never trusted by a blind path** ("Installation media" below). Profiles live in `~/.config/sysdeck/machines/*.toml` (listed in the panel), and any profile can be **imported or exported by an explicit path** (the Files pick mode); **import always shows the review screen first**.
- **Edit hardware** through typed calls: add and remove a disk, a NIC, a USB device, a CD-ROM (change media); vCPU count and memory live or for the next boot (`live` and `config` flags, shown, and "needs power-off" said when it does); boot order.
- **Snapshots:** list as a tree, create, revert, delete, for **internal qcow2** snapshots and the metadata libvirt keeps (disk-only or with memory for a running VM). Relation with host snapshots (LVM, ZFS, Btrfs): they are **different layers**; a host snapshot of the image's volume of a running VM is only crash-consistent unless the guest agent freezes the file system (`Domain.FSFreeze`, `qemu-guest-agent`). The future backup module (which snapshots the volume under the pool) will use libvirt's `FSFreeze`/`FSThaw` pair; **not built here**, and no code of this panel touches `sysdeck-zfsd` or the volumes module.
- **Storage pools and volumes:** list, state, capacity and allocation; create a volume (size bounded), delete one (pinned, confirmed), upload of an ISO is a **path in a pool** or the pick mode of Files (like the PPD of `printing.md`) turned into a pool volume by libvirt only if it can without opening the file as root; otherwise the user puts the ISO in the pool folder. Defining a new pool (a directory, a LVM or ZFS-backed pool) is **not** built in step 1.
- **Virtual networks of libvirt:** list, start, stop, autostart, show DHCP leases and the bridge; define the default NAT network from a template. Editing firewall rules of libvirt's networks is **not** built (the Firewall panel owns nftables/firewalld).
- **Consoles:** the serial console in the Terminal panel (a stream pty, see below), and the graphical one by hand-off (below).
- **Performance:** CPU, memory (balloon), disk and network per domain from libvirt's bulk stats (`cpu.time`, `balloon.current`, `block.*.rd/wr.bytes`, `net.*.rx/tx.bytes`), sampled every 2 s only while the panel is shown (`Outbox::rest`), rates computed from counters, a ring buffer of 120 samples in memory, no file.
- **Clone** (a new uuid, new MAC, copies of the disks through a pool volume clone), and **import/export** of TOML.

**Not built:** live migration, save to file and restore (`save`), managed save beyond what libvirt does by itself on host shutdown, memory dump and core dump, device hot-plug of PCI passthrough (offline only), nested virtualization settings, NUMA pinning, CPU pinning, iothreads, QEMU monitor access (`qemu-monitor-command` is the same door as `qemu:commandline`: never), `virsh`, remote hosts (`qemu+ssh://`, TLS), Xen/LXC/VirtualBox, a SPICE or VNC viewer of our own (decided: none), nwfilter, secrets objects, PCI hot-plug, a driver ISO download (virtio-win), creating pools, and cloud-init generation.

### Graphical console: an external viewer, not ours (decided)

Drawing SPICE (channels, compression, USB redirection, clipboard, audio, GL) is a project of its own; VNC alone is smaller but gives neither clipboard nor USB nor audio. **Decided: sysdeck has no viewer of its own, at first.** The panel shows how to connect (a SPICE unix socket or `127.0.0.1` port from the XML) and offers **"open in viewer"**, which asks the desktop launcher (`sysdeck-window`'s launcher, `desktop.md`) to start `remote-viewer` or `virt-viewer` with a **fixed argv**: `spice+unix:///path` or `spice://127.0.0.1:PORT`, built from validated parts (a socket path under the connection's runtime folder, a port 1-65535), never through a shell and never with a password on the command line. The viewer runs as a **transient, sandboxed user unit** (see "Outside advice", `vm-viewer-sandbox`). This is **an exception to "no spawned program"**, limited to those two programs, that argv and that unit, **in force** (decided 2026-12-18). A viewer of our own would need its own record.

### Serial console

Through the transport, as a stream: libvirt-dbus's `OpenConsole` (an fd) if step 1 confirms it, otherwise the RPC client's stream (the `Hypervisor` trait has one `open_console` that both implement); shown in the Terminal panel as a tab whose child is an fd, not a spawned `virsh console`. A `unix` serial socket is **not** used for system VMs (the socket is owned by `qemu`, and no sysdeck process joins that user). Escape sequences from the guest are not forwarded to the host terminal (`terminal.md`): the console goes through the same filter as any untrusted stream.

## Security rules

- **Untrusted input.** Domain XML, names, descriptions, volume names, snapshot descriptions, guest-agent replies, stats. Bounds before allocating: XML 1 MiB, 500 domains, 200 volumes per pool, 100 snapshots per domain, 1 KiB per text, console chunks 64 KiB, TOML 256 KiB. Control characters, ESC, bidi and zero-width characters go through one `sanitize` before display or journal. A malformed reply is an `Err`, never a panic.
- **polkit (through the RPC client of `qemu:///system`; libvirt-dbus is not judged per user):** read actions for the list and the details (`org.libvirt.api.domain.getattr`, `.read`), `start`, `stop`, `write` (define, attach, set vcpus, set memory), `snapshot`, `delete`, `network.*`, `storage-pool.*`, `storage-vol.*`; the exact ids and defaults are listed at step 1 from the installed policy files and written here, and **verified by tests, not trusted** ("polkit actions are verified, not trusted" above). The session connection has no polkit at all. No privileged broker of ours is built.
- **Least privilege.** Nothing of ours is root or holds a capability; no group is added to the user. The user is told, once, if they are in the `libvirt` group ("this makes this program able to act as root; sysdeck does not need it").
- **Confinement is libvirt's** (sVirt: SELinux or AppArmor, cgroups, namespaces). The panel reads and shows it (a domain with `seclabel type='none'` is flagged, never created).
- **Names are keys, not trust.** A domain is addressed by uuid (a 16-byte value), never by a name taken from text, in every call after the list.
- **Not running or not installed.** No `org.libvirt` on the bus: one translated message, "libvirt-dbus is not installed" or "libvirtd is not running", and no table. The panel does not start units; the Services panel does. A refused action marks that action only.
- **Journal.** The program keeps no log of its own; libvirt and polkit log.

## Where a user service, a bar indicator and polkit fit

- A **user service** `sysdeck-machinesd` is useful only for what must watch while the TUI is closed: the count of running machines for the bar (like `sysdeck-printingd`), a notification when a machine **crashes** or stops by itself, and (later) the stats sampler. It follows the same pattern (`owners`, `confine`, contract in `sysdeck-core`, state in memory), subscribes to lifecycle **signals** of libvirt-dbus as a trigger and re-reads on each (a signal is never state). **Built last** (decided), after everything else; until then the panel polls without it.
- **Bar indicator:** an icon with the number of running machines, a distinct state when one has **crashed** or is **paused** by an I/O error (`reason`), left click opens the panel, right click a menu with the machines and start/stop (the actions go through the panel's backend with the pin, never from a signal). Hidden when libvirt is absent or no machine exists.
- polkit is asked by the **agent of the TUI**; the bar menu and `sysdeck-polkit` (the password window) cover the desktop.

## Layout

- `crates/sysdeck-machine-spec`: the TOML schema, newtypes, bounds, cross-checks, presets. No D-Bus, no XML, no graphics, `forbid(unsafe_code)`. Files under 300 lines (`schema` split by device kind).
- `crates/sysdeck-machine-xml`: the XML **writer** (spec to domain XML, fragments for attach/detach), the XML **reader** (domain XML to a read-only view, the list of unmapped elements, the hash of the inactive XML), the refusals. No D-Bus. Depends on `quick-xml` and `sha2` after their check.
- `crates/sysdeck-libvirt`: the trait `Hypervisor` (domains, networks, pools, volumes, snapshots, stats, console), its bounded types, the **contract test-suite** (generic over any implementation) and the in-memory fake. Methods take `CheckedPath`, `PoolVolumeRef`, `DomainUuid` and `Applicable`, never `String`.
- `crates/sysdeck-libvirt-dbus`: the libvirt-dbus implementation (`zbus` proxies; a foreign interface, so no contract in `sysdeck-core`), run against the contract suite and a fake `org.libvirt` service.
- `crates/sysdeck-libvirt-rpc`: the **own safe-Rust client** of libvirt's RPC socket (packet framing, XDR codec for the subset of procedures, authentication, events, bounded and fuzzed), the same trait, the same contract suite, a fake RPC server.
- `crates/sysdeck-machines`: the panel (`pub fn panel()`), own `locales/` (en-US and es-ES, same keys), review screen, wizard, dangerous-action screens, pinning.
- `crates/sysdeck-machine-paths`: the storage guard (below): paths, images, ISO verification, backing chains from libvirt's answer; a library, not a process.
- Last: `crates/sysdeck-machinesd` (user service, contract in `sysdeck-core`) and the bar indicator in `sysdeck-bar`.
- Shell: optional dependency and feature `machines`, one line in `registry.rs`, shortcuts, an icon (`icon-font.md`).

## An example profile

```toml
schema = 1
name = "win11-dev"
description = "Windows 11 development machine"
# uuid = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11"   # optional; generated if missing
connection = "session"                  # session | system (system needs the later PR)
machine = "q35"
template = "windows11"                  # clock and Hyper-V enlightenments, nothing else
boot = ["cdrom", "disk"]
autostart = false
video = "virtio"
sound = "ich9"
usb_redirect = 2

[firmware]
type = "uefi"
secure_boot = true
tpm = { model = "crb", version = "2.0" }   # needs swtpm on the host

[cpu]
mode = "host-passthrough"               # host-passthrough | host-model | named
sockets = 1
cores = 4
threads = 2

[memory]
size = "8GiB"
balloon = true

[graphics]
type = "spice"                          # spice | vnc
listen = "socket"                       # socket | local (127.0.0.1)
gl = false

[channels]
guest_agent = true
clipboard = false                       # opt-in per machine, an explicit ephemeral bridge

[[disks]]
id = "system"
bus = "virtio"                          # virtio | sata | scsi
cache = "none"                          # none | writethrough | writeback | directsync | unsafe (confirm)
discard = "unmap"
source = { new = { pool = "default", format = "qcow2", size = "80GiB" } }

[[disks]]
id = "install"
cdrom = true
bus = "sata"
source = { volume = { pool = "isos", name = "Win11_24H2.iso" } }
sha256 = "<hash the user got from the vendor>"   # required before it is attached

[[disks]]
id = "drivers"
cdrom = true
bus = "sata"
source = { volume = { pool = "isos", name = "virtio-win.iso" } }
sha256 = "<hash the user got from the vendor>"

[[networks]]
type = "nat"                            # nat | bridge | macvtap (confirm); mac = "auto"
network = "default"
model = "virtio"

# [[shared_folders]]                    # needs a confirmation, read-only by default
# tag = "share"
# host_path = "~/vmshare"
# read_only = true

# [[host_devices]]                      # typed and in the schema; cannot be applied yet (see below)
# pci = "0000:03:00.0"
# also = ["0000:03:00.1"]
```

**Passthrough is in the schema from version 1 but cannot be applied yet** (decided): `host_devices` (PCI and USB) and the typed fields that go with them exist so that no later change breaks `schema = 1`, and a profile that uses them **loads and is shown** in the review screen. **The block is in the validator, in both directions, not in the UI.** (a) **When a profile is read** (import, load from `~/.config/sysdeck/machines`, a hand-edited file) the validator turns it into either a `Draft` (what the review screen shows, host devices included, flagged "cannot be applied yet") or, only if it has no enabled host device, an **`Applicable`**. (b) **`Applicable` is the only type the backend and the XML writer accept**, it has a private constructor that only the validator calls, and **it has no field that can hold an enabled `hostdev`** (the host devices of an `Applicable` are an empty-only type until step 12), so a device cannot reach `DomainDefineXML` or an `AttachDevice` fragment by any path: it is unrepresentable, not checked later. (c) **When XML is written**, the writer takes `Applicable` and has no function that emits `<hostdev>`; a second check in the writer rejects the element if one were ever added by mistake (defence in depth, tested). A single constant `HOST_DEVICES_ENABLED = false` in `sysdeck-machine-spec` selects the empty-only type; it is flipped, with the real type, in the PR of step 12 (the IOMMU and polkit milestone), not before, and a test fails if the constant and the type disagree. Reading an existing domain with a `<hostdev>` shows it and never edits it. The second GPU the user keeps for VMs with `vfio` is a `host_devices` entry: the profile lists **every function of the IOMMU group**, and the review screen shows the group read from `/sys/kernel/iommu_groups` (read only) and refuses the profile if a member is missing or is the host's boot GPU. Binding the card to `vfio-pci` at boot (`vfio-pci.ids=`, `modprobe` options) is a kernel setting and belongs to the Boot module (`kernel-and-boot.md`), not here; libvirt's `managed='yes'` does the rebinding at start.

## The storage guard (`sysdeck-machine-paths`, decided: not merely advisory)

Every path that can reach the backend is turned into a `CheckedPath` (or a `PoolVolumeRef`, which has no path at all and is preferred: libvirt resolves it) by this crate, **at the call site, immediately before the backend is invoked**, not when the profile was loaded; the backend accepts nothing else.

- **Allow-list.** Explicit and canonical: the pool targets, the image folder of the connection (`~/.local/share/libvirt/images` for session), and what `[machines] allowed_paths` of `config.toml` adds (canonicalized once at load; a folder that is a symlink, `/`, `/home`, `/etc`, `/var`, `/dev`, `/proc`, `/sys` or the home itself is refused as an entry).
- **Resolution without symlinks.** The path is walked component by component from an already-open directory file descriptor of the allow-list entry with `openat2` and `RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS | RESOLVE_BENEATH` (through `rustix`'s safe API, or `std` with `O_NOFOLLOW` per component and `fstat` where `rustix` is not already in the tree; no `unsafe` of ours; the dependency check is step 2). `..`, a symlink anywhere in the path, a path that leaves the entry, a non-regular file (FIFO, device, directory) and a size over the bound are refused. Hard links are shown (`st_nlink > 1`) and need confirmation.
- **Ownership of the folders.** Each directory from the allow-list entry down must be owned by the user (session) or by root (system) and **not writable by group or others**; otherwise the entry is refused. This is what closes the race below: nobody but the user (or root) can swap a path component.
- **Backing chains from libvirt's XML.** For every disk the nested `<backingStore>` chain of the domain XML (and the volume XML of the pool) is read, never the qcow2 header by us: each link must be a pool volume or inside the allow-list, depth at most 8, no loop, no link writable except the top, and no link that is `/dev/...`. A chain that leaves the allow-list makes the machine **locked** (shown, not edited, not exported).
- **Pool membership** is checked at the same moment: the volume must be listed by the pool, with the key and capacity pinned.
- **What remains a race, said honestly.** libvirtd opens the path itself, later and by name, so between our check and its open the file can change if someone with write access to a directory on the path swaps it. With the ownership rule above the only such person is the user themselves (or root), who could define the VM anyway; for pool volumes libvirt resolves them itself and the window does not exist; sVirt confinement and the `dynamic_ownership` label limit the damage of anything else. There is no way to hand libvirt an open file descriptor for a disk through `DefineXML`, so the race cannot be removed, only narrowed to a party with equal rights. Hard-link and bind-mount tricks by a third party are closed by the ownership rule and by refusing `nlink > 1` without confirmation.

## Installation media (the ISO is verified, never trusted by a blind path)

A disk with `cdrom = true` and a user-supplied ISO (and the virtio-win ISO) is attached only in one of two states, shown in the review screen: **`Verified`**, the SHA-256 the user wrote in the profile (`sha256 = ...`, from the vendor's page) matches the one the program computes now; or **`UserConfirmed`**, no hash was given, the program shows the computed SHA-256, size and the volume, and the user states the origin (a short text kept in the machine's `<metadata>`) and confirms having compared it with the vendor's page. Never attached: a file whose hash does not match, or one that has not been through either state. The file is opened through the storage guard (`O_NOFOLLOW`, regular file, at most 8 GiB, read in streaming, hash computed in a job), is attached **read-only**, and its size and inode are pinned at verification and re-read before the attach; if they changed it is hashed again. The program **downloads nothing** (no virtio-win, no Windows image). Honest limit: libvirt opens the ISO itself afterwards, narrowed as in the guard above.

## The transport, with the effort of each (the central question)

| Option | `unsafe` | Effort | Risk | Verdict |
| --- | --- | --- | --- | --- |
| libvirt-dbus | none of ours | smallest: `zbus` proxies, about 1 PR for reads | availability: packaged on Fedora and Debian, no known NixOS module, not on every distro; some calls (console fd, stats) unverified | **transport of `qemu:///session`** (decided 2026-12-18); not for the system connection (polkit finding below) |
| Own safe-Rust client of the RPC socket (XDR) | none | about 2,000 lines, 4-5 PRs for about 40 procedures, plus fuzzing of the packet decoder; follows protocol versions | maintenance; polkit auth on the socket goes through the daemon (peer credentials) so it works the same | **transport of `qemu:///system`** (decided 2026-12-18; also the only way to the serial console): own crate, same trait, same contract suite, built right after the session path |
| `virt` FFI crate in-process | the dependency's, large C | smallest after libvirt-dbus | C parser of hostile XML and guest text inside the TUI | rejected |
| Isolated FFI helper (own process, one audited and fuzzed boundary, no network, no capability) | in the helper only, needs a record of its own | 2-3 PRs plus an IPC protocol of ours | a second protocol to keep, still C | only if both options above fail |

## Outside advice, evaluated (2026-12-18; advice, not a decision)

**1. Zero `unsafe`.** *Accepted.* Same choice as above: libvirt-dbus, with our own safe client as a designed second implementation, FFI only isolated and last. *Adapted:* the **matrix check is now step 1's exit condition**: for each distribution in `packaging.md` (NixOS, Fedora, Debian/Ubuntu, Arch, and the fifth the user names) record by `busctl introspect` whether libvirt-dbus is packaged, enabled by its units and has the calls we need; **if libvirt-dbus is missing somewhere, the shell uses the own client there (it is built and tested from the start, see Decisions).** *Rejected:* **QMP.** The QEMU monitor is a per-VM socket owned by `qemu`, has no polkit, no definition of domains and is the same door as `qemu-monitor-command` and `qemu:commandline` (arbitrary host-affecting commands); libvirt owns it and so must we leave it alone. Business logic, XML and path policy stay in safe Rust, `forbid(unsafe_code)`, and the workspace lints `unwrap_used`, `expect_used` and `panic` to deny in these crates (a test of the lint list).

**2. Hardened subservices.**
- `vm-control` (a privileged service for `qemu:///system`, VFIO, bridges): *rejected.* `libvirtd` already is the privileged daemon, with polkit (per user on its socket), ACLs, sVirt and cgroups; a root service of ours in front of it would only **duplicate that and add a second root-equivalent surface** that has to hold a capability to do what libvirt already does with `managed='yes'` (detach, reattach, bridge setup). libvirt-dbus is already a hop with its own account, gated by the bus policy. The decision "no admin service of ours" stands, and a unit that gains `CAP_SYS_ADMIN` or `CAP_NET_ADMIN` for convenience is exactly what `AGENTS.md` forbids. sysdeck never writes `driver_override` or `/sys/bus/pci`.
- `vm-session-broker`: *rejected.* Session libvirt is unprivileged and the user's own; a broker between the TUI and it adds a hop and no boundary.
- `vm-storage-guard`: *adapted into a library module, not a process* (a process would add no boundary: it would hold the same rights as the panel). A small safe crate `sysdeck-machine-paths` (on a `Filesystem` trait, like `sysdeck-files`) validates every path and image **before it is put in a profile or fragment**: canonicalization, no `..`, no symlink leaving the allowed folder, `O_NOFOLLOW` opens for ISOs, regular files only, size and extension checks. **Backing-file chains are validated from libvirt's own answer** (the nested `<backingStore>` of the domain XML, and the volume XML of the pool), not by parsing qcow2 headers ourselves: each link must be a pool volume or inside an allowed folder, depth at most 8, no loop, none writable except the top. **Strengthened by the user's decision: not merely advisory**, see "The storage guard" above, with its honest account of the race that libvirt's later open leaves.
- `vm-viewer-sandbox`: *accepted, adapted.* The viewer hand-off is already a separate process with no libvirt access. It is started as a **transient user unit through systemd's D-Bus** (not `systemd-run`, no shell): `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome=read-only` except what the viewer needs, `PrivateTmp`, `RestrictAddressFamilies=AF_UNIX AF_INET` limited to the one socket or `127.0.0.1` port (`IPAddressAllow`), `SystemCallFilter=@system-service`, `RestrictNamespaces`, no access to the session bus services of sysdeck (`sysdeck-owners` already refuses it). The **clipboard** is a setting **per machine, off by default, in the profile** (`channels.clipboard: false`; the example above is changed), written as libvirt's `<clipboard copypaste='no'>` and `<filetransfer enable='no'/>`; it cannot be turned on for a profile with `host_devices` without the **C** confirmation, and the review screen says so. SPICE's agent clipboard is **bidirectional** and cannot be made one-way by libvirt, so the record says "on or off", not "guest to host only"; size bounds are the viewer's, not ours, and are stated as such. It fits `clipboard.md`: nothing reads the history unless the user uses it, and `sysdeck-clipboardd` records only what reaches the host clipboard through the viewer; **decided: text copied by the guest never enters `sysdeck-clipboardd`'s history**; when the user enables the clipboard for a machine it is an **ephemeral, explicit bridge** between the viewer and the host clipboard, never stored in the global history and never triggering an automatic action (no paste, no open, no run).

**3. VFIO and GPU passthrough.** *Accepted, with two adaptations.* Already: **C+** confirmation, the whole IOMMU group listed and required. Added: the group is **refused** if it contains the host's boot GPU (`boot_vga`), the controller of a mounted file system (root, `/boot`, any pool in use), the NIC that carries the default route, or a device bound to a driver the host is actively using; PCIe root ports and bridges of the group (ACS) are shown, not counted as critical. *Adapted: "clean-restore hook if the boot fails".* A hook is exactly what the record refuses (libvirt hooks are host scripts). Instead: (a) a profile with passthrough **cannot enable autostart** without **C+** (it would grab the device at boot); (b) libvirt's `managed='yes'` reattaches the host driver when the domain stops, and the panel offers **"give the device back to the host"** (libvirt's `NodeDeviceReAttach`, to be verified in libvirt-dbus) with the device pinned; (c) the case that really breaks a boot, binding the only GPU to `vfio-pci` **from the kernel command line**, belongs to the Boot module and is handled there by writing a **separate boot entry** and leaving the normal one as the default (`kernel-and-boot.md`), which is a restore path that needs no hook.

**The user's own notes, checked.** (a) libvirtd is the privileged daemon and does polkit itself: *true*, confirmed above; no privileged service. (b) `managed='yes'` detaches and reattaches PCI devices: *true*, so sysdeck writes no sysfs. (c) Storage guard as a library: *true* (above). (d) The viewer sandbox fits `clipboard.md`: *true*. (e) KubeVirt and Cloud Hypervisor are not the target: *agreed*, the target is virt-manager parity on libvirt/QEMU-KVM; they are out of scope and not in the schema.


## Build steps

Order decided 2026-12-18 (see Decision 13): the transport of `qemu:///system` is our own RPC client, so it moves forward; `sysdeck-machine-paths` and the review screen are explicit dependencies of every flow that creates or imports.

1. Done: this record accepted, plus the checks of libvirt-dbus and of the licenses of the dependencies (see "Built / Verified").
2. Done: `sysdeck-machine-spec`: TOML schema, newtypes, bounds, `Draft` and `Applicable`, the `HOST_DEVICES_ENABLED` switch, hostile-TOML tests, one example per feature.
3. `sysdeck-machine-xml`: the writer (takes `Applicable` only) with golden files, and the reader with the list of unmapped elements, the locked state and refusals; hostile-XML tests.
4. Done: **`sysdeck-libvirt` first:** the `Hypervisor` trait, the bounded types, the fake and the **contract test-suite**. Nothing below is written before the contract exists.
5. Done: `sysdeck-libvirt-dbus` against a fake `org.libvirt` on a private bus: read operations (list, XML, stats), **`qemu:///session` only** (libvirt-dbus is the transport of the session connection, where there is no polkit and the user bus is the identity).
6. Done: `sysdeck-machines` panel, read-only, session connection: list, state, detail, "not installed" screens, sanitizing.
7. Lifecycle actions with pinning (start, shut down, force off, reboot, pause, resume, autostart), session connection.
8. **Dependencies of every create or import flow:** `sysdeck-machine-paths` (the storage guard, ISO verification) and **the import review screen** with the dangerous-option levels. **No create, import, clone or wizard flow is enabled before both exist**, on either connection.
9. **`sysdeck-libvirt-rpc`, the transport of `qemu:///system`** (not a fallback). Sub-steps, each its own PR, each run against the same contract suite:
   - 9a. Packet framing and the XDR codec, bounded, with fuzzing (declared length, endless stream, bad XDR, deep or huge arrays and strings: `Err`, never a panic or a huge allocation).
   - 9b. Connect and authentication on the socket (`/run/libvirt/libvirt-sock`, identity by socket peer; no `libvirt` group), protocol version and handshake.
   - 9c. The subset of procedures the panel needs (list, XML, define, lifecycle, stats, pools and volumes, networks, snapshots, `OpenConsole`), each with its polkit action in the table.
   - 9d. Events (domain lifecycle) and reconnection after a disconnect.
10. **Contract tests against a real libvirtd.** The contract suite of the RPC client also runs in the NixOS VM tests of the distributions we can run, with a real `libvirtd` and polkit: actions denied without authorization (rejection by polkit, shown to the user), disconnects and restarts of the daemon, frame and XDR limits against the real server. Not only mocks: the fake server and the real daemon must agree.
11. Create from a profile and the wizard (requires step 8), pools and volumes.
12. **Enable `qemu:///system`:** the polkit-action table checked by those VM tests, then the system connection in the panel through the RPC client.
13. Edit hardware (disks, NICs, vCPU, memory, boot order, CD-ROM media); snapshots; virtual networks.
14. Performance graphs; **serial console in the Terminal** (RPC client only: libvirt-dbus has no `OpenConsole`); the viewer hand-off with its transient unit.
15. Export to TOML, the locked state and the unmapped-elements screen; clone.
16. Host devices (USB, then PCI with the IOMMU-group check; the `HOST_DEVICES_ENABLED` switch and the real type), shared folders.
17. NixOS module (`virtualisation.libvirtd`, libvirt-dbus, swtpm, OVMF) and packaging notes, reviewed before use.
18. **Last:** `sysdeck-machinesd`, the bar indicator and the notifications.

### The doubled transport risk

Two implementations of one trait (libvirt-dbus for the session, the RPC client for the system) can **drift**: the same call may differ in error mapping, ordering, limits, what a missing capability returns, or what a refusal looks like. The mitigation is structural: **one contract suite, generic over the transport, runs against the fake, against `sysdeck-libvirt-dbus` and against `sysdeck-libvirt-rpc`**, and a behavior is part of the contract or it is not allowed to differ. A difference found is fixed in the contract first. Capabilities that exist in one transport only (the serial console) are a declared capability of the trait ("not available through this transport"), never a silent difference.

## Tests

- **Unit:** every bound at the limit and one over it (TOML size, depth, counts, name, sizes); date-times refused; unknown fields refused per struct; `schema = 2` refused; newtypes (names with `/`, `..`, newline, `<`, `&`, `"`, NUL, a 65-character name, MAC forms, PCI and USB ids, `8 GiB` vs `8GiB`, overflow of `ByteSize`); every refusal of "Source of truth" has a test in both directions (writer cannot produce it, reader flags it); pinning logic; state mapping; the cross-checks; the storage guard (symlink in the middle, `..`, relative, `/dev/sda`, `$HOME`, FIFO, group-writable folder, `nlink > 1`, a swap of a component between two calls, a backing chain that loops, is 9 deep or leaves the list); ISO verification (hash mismatch, no hash, size change after verification).
- **Passthrough is blocked in the validator, both ways:** a hand-edited TOML with `host_devices` loads as `Draft` and **cannot be turned into `Applicable`**; a test proves `Applicable` has no way to hold an enabled host device (a compile-fail test of the type, and a test that the XML writer given every profile of the corpus never emits `<hostdev>`); the writer's second check rejects a `<hostdev>` forced into its input; the constant and the type agreeing is a test; an imported profile and a file in `~/.config/sysdeck/machines` take the same path.
- **Round trip and golden files:** each example profile -> XML equals the reviewed golden file; XML -> view equals the typed model; the hash of the inactive XML is stable across runs. **Hostile values** in every string field (`</name><qemu:commandline>`, `"`, `'`, `]]>`, `&amp;`, entity bombs, NUL, bidi, 1 MiB) come out escaped as text, produce no element or attribute that was not written by our code, and the result parses; a test greps the XML crates for `format!`/`push_str` building markup.
- **Hostile XML in the reader:** `<!DOCTYPE>`, external entities, depth 10,000, 10 MiB, an attribute with a NUL, an unterminated element, a huge number of devices: `Err`, never a panic or an allocation of the declared size.
- **One contract suite, both implementations, rejection paths included.** The `Hypervisor` contract tests in `sysdeck-libvirt` are generic and run against the fake, `sysdeck-libvirt-dbus` (fake `org.libvirt` on a private bus) **and** `sysdeck-libvirt-rpc` (fake RPC server on a private socket). They cover the **rejection paths as much as the happy path**: invalid and escaping paths, hostile profiles, refused elements (`qemu:`, unlisted `hostdev`, `seclabel none`), a changed uuid or XML hash (pinning mismatch) aborting **before** any call, a polkit denial shown, truncated, oversized and malformed replies (declared length of 4 GiB, endless stream, bad XDR) giving `Err` and never a panic or a huge allocation. A refused request must never be seen by the fake: the fakes record every call and the suite asserts none was made. The RPC client's decoder is also fuzzed.
- **polkit actions:** the table of operations and actions is checked against the installed `.policy` files in CI, and against real polkit in one VM per distribution with an agent that denies and then allows, **through the RPC client** (step 12).
- **Mutation:** `cargo mutants --test-workspace false -p sysdeck-machine-spec -p sysdeck-machine-xml -p sysdeck-machine-paths -p sysdeck-libvirt -p sysdeck-libvirt-dbus -p sysdeck-libvirt-rpc -p sysdeck-machines` (TMPDIR on disk); **the RPC client is mutated with the same suite as libvirt-dbus**, and a surviving mutant in a bound, a refusal, the pinning or a rejection path is a failure in either.
- **Types:** `forbid(unsafe_code)` in every crate, `unwrap_used`, `expect_used` and `panic` denied; newtypes above (`CheckedPath`, `PoolVolumeRef`, `DomainUuid`, `Applicable`); en-US/es-ES keys test.
- **Not testable here:** a real libvirt with KVM, a passthrough card, swtpm and OVMF, a Windows guest; checked by hand on hardware before release, in a session connection first.

## Decisions (the user, 2026-12-18)

1. **libvirt-dbus first, and the own safe-Rust RPC client is in the design from the start:** a defined crate (`sysdeck-libvirt-rpc`), the same `Hypervisor` trait and the same contract and mutation suite as the libvirt-dbus implementation (steps 4 and 8). `virt` FFI rejected.
2. **Only `qemu:///session` in the first PR;** `qemu:///system` in a later PR (step 12), after the polkit actions are verified on the five distributions by explicit CI and VM tests of the authorization contract, not trusted to the daemon's defaults.
3. **Graphical console: an external viewer** (`remote-viewer` or `virt-viewer`), fixed argv, transient sandboxed user unit; no viewer of our own.
4. **No free XML and no `qemu:` namespace, ever;** a machine that carries them is shown as **locked / not exportable**.
5. **PCI and USB passthrough are typed in the schema from version 1, but blocked in the validator** until the IOMMU and polkit milestone: a profile that uses them loads and is shown but cannot be applied (`Draft` vs `Applicable`, both directions).
6. **Allowed folders:** pools, the images folder and what `config.toml` adds, as an explicit canonical allow-list; the **storage guard is not merely advisory** (no symlinks, `openat2`-style resolution without `unsafe`, owner and mode of folders, pool membership checked at the call site, backing chains from libvirt's XML); what stays a race because libvirtd opens later is stated in "The storage guard".
7. **The profile format is TOML, not YAML.**
8. **User service and bar indicator: yes, at the end** (step 14).
9. **Profiles live in `~/.config/sysdeck/machines/*.toml`,** plus explicit import and export by path; import shows the review screen first.
10. **Templates `windows11` and `linux`, with virtio-win;** the ISO is supplied by the user and **verified** (a hash the user provides, or a confirmed origin with the computed hash shown), never trusted by a blind path; nothing is downloaded.
11. **Clipboard of a machine:** off by default; text copied by the guest **never enters `sysdeck-clipboardd`'s history**; when enabled for a machine it is an ephemeral, explicit bridge that triggers no automatic action.
12. **No privileged broker of ours is built** (no `vm-control`, no `vm-session-broker`); the authorization contract verifies the polkit actions in tests.
13. **Transport, DECIDED 2026-12-18.** `qemu:///system` goes through our own safe-Rust libvirt RPC client (`sysdeck-libvirt-rpc`) talking to the libvirtd socket: identity by socket peer, polkit per action decided by libvirtd itself. It is also the only way to the serial console, since libvirt-dbus has no `OpenConsole`. `qemu:///session` goes through libvirt-dbus. This supersedes the "libvirt-dbus first, RPC as second implementation" wording of Decisions 1 and 2 and the first order of the build steps. The RPC client moves forward with its own sub-steps and real-libvirtd contract tests, and `sysdeck-machine-paths` plus the import review screen are explicit dependencies of every create or import flow. The doubled transport risk and its mitigation (one contract suite over both and the fake) are stated under "Build steps".


### Decisions (the user, 2026-12-18), round 2

14. **The `nvme` disk bus is refused** by the validator of `sysdeck-machine-spec` (fail fast), with a clear error; it is not in the accepted set of the writer.
15. **Name of the volume of a new disk:** `<machine>-<disk id>.<ext>` in its pool. Step 11 (creating volumes) follows this convention, the same one the writer already uses.
16. **A plain PCI or USB `<hostdev>` locks the whole machine** (reader: `LockReason::Hostdev`); passthrough is not executable until the VFIO milestone.
17. **Correction of the polkit model for libvirt-dbus.** Earlier text of this record said polkit decides per user through libvirt-dbus. That is false: libvirt-dbus 1.4.1 does not pass the D-Bus caller to libvirt, so polkit judges the service account `libvirtdbus`. For `qemu:///system` the per-user polkit model holds only through **our own RPC client** (Decision 13), where libvirtd reads the identity from the socket peer. Through libvirt-dbus the access is gated by the **bus policy** (only root and the `libvirt` group), and no sysdeck process joins that group. The table of polkit actions and the "agent denies, then allows" VM tests apply to the RPC client only.
18. **Explicit metadata, not guessing.** The template and the origin note of an ISO (Decision 10) are stored in one `<metadata>` element of the domain, in ONE fixed namespace, `https://sysdeck.dev/ns/machine/1`, with typed, bounded attributes only and no free text beyond the bounded fields. The writer writes it and the reader reads it; `verify` allows exactly that element and refuses every other `<metadata>` and namespace (and `qemu:`). When it is absent the template is unset: there is no `<clock offset='localtime'>` heuristic any more.

## Built / Verified

### Step 1: checks (2026-12-18, docs only)

Sources: the `libvirt-dbus` repository on GitLab (`master`, last commit 2026-11-09; `meson.build`, `data/org.libvirt.*.xml`, `data/system/*`, `src/connect.c`, `src/domain.c`, read through the GitLab API), libvirt's pages `acl.html`, `aclpolkit.html` and `dbus.html`, Repology (`/api/v1/project/libvirt-dbus`), nixpkgs (`pkgs/by-name/li/libvirt-dbus/package.nix`, `nixos/modules/virtualisation/libvirtd.nix`) and the crate manifests in the local registry. **Not verified:** nothing was run (`busctl introspect` needs a machine with libvirt-dbus; this was done from sources and package metadata); the polkit defaults of `org.libvirt.api.policy` were not read from an installed file; the packages were checked by version in Repology, not installed.

#### Availability of libvirt-dbus

| Distribution | Package | Version | Enabled by the distribution |
| --- | --- | --- | --- |
| NixOS (25.11, 26.05, 26.11, unstable) | `libvirt-dbus` | 1.4.1 | Yes: `virtualisation.libvirtd.dbus.enable` exists in nixpkgs (adds the `libvirtdbus` user and group and the package to `systemd.packages`). The record's "no known module" was wrong. |
| Fedora 40 to 45, Rawhide | `libvirt-dbus` | 1.4.1 | Package; started by D-Bus activation |
| AlmaLinux 9 (also CentOS Stream 9 and 10, Rocky 9) | `libvirt-dbus` (AppStream) | 1.4.1 | Package; AlmaLinux 8 has 1.3.0 |
| Debian 12, 13, 14 | `libvirt-dbus` | 1.4.1 (Debian 11: 1.4.0) | Package |
| Ubuntu 22.04 to 27.04 | `libvirt-dbus` (universe) | 1.4.1 (20.04: 1.3.0) | Package, in `universe`, not `main` |
| Arch | `libvirt-dbus` (extra) | 1.4.1 | Package |

**Exit condition** ("if two of five lack libvirt-dbus, the own RPC client becomes first choice"): **not met; none of the five lacks it.** libvirt-dbus stays the first choice for the session connection and the own client the second, as decided. Cautions: 1.4.1 is from 2021-06 and is still the last release (the repository is alive, releases are rare), and Ubuntu has it in `universe`. But see the polkit finding below, which is a stronger reason to use the own client for the system connection.

#### Names against what the record assumed

- **Confirmed.** `org.libvirt.Domain`: `Create`, `Shutdown`, `Destroy`, `Reboot`, `Suspend`, `Resume`, `Undefine`, `GetXMLDesc`, `AttachDevice`, `DetachDevice`, `UpdateDevice`, `SetVcpus`, `SetMemory`, `SnapshotCreateXML`, `ListDomainSnapshots`, `FSFreeze`, `FSThaw`, `GetStats`, `MemoryStats`, `GetState`, `ManagedSave`. `org.libvirt.Connect`: `DomainDefineXML`, `ListDomains`, **`GetAllDomainStats`** (the bulk stats call exists), `ListNetworks`, `ListStoragePools`, `GetCapabilities`, `GetDomainCapabilities`, `ListNodeDevices`. `StoragePool`: `StorageVolCreateXML`, `StorageVolCreateXMLFrom`, `ListStorageVolumes`, `Refresh`. `DomainSnapshot`: `Revert`, `Delete`, `ListChildren`, `GetParent`, `IsCurrent`. `Network`: `Create`, `Destroy`, `GetDHCPLeases`, `Update`.
- **Different from the record.** (1) **There is no `OpenConsole`.** The only descriptor call is `OpenGraphicsFD`. The serial console cannot come through libvirt-dbus: `open_console` of the `Hypervisor` trait is implemented by the own client only, and libvirt-dbus answers "not available through this transport" (a capability of the trait, not an error). Step 10 must be planned with that. (2) **Autostart is a read-write property** (`Autostart`, `b`) of `Domain`, not a `SetAutostart` method. (3) `NodeDeviceReAttach` was **not** looked for in `org.libvirt.NodeDevice`; it matters only at step 12 and stays unverified.
- **Bus names.** System connection: `org.libvirt` on the **system** bus (service `libvirt-dbus.service`, `DynamicUser=yes`); session connection: `org.libvirt` on the **session** bus, started by D-Bus activation. Same well-known name, different buses.

#### polkit: the record's model does not hold for the system connection (needs the user)

`src/connect.c` opens **one** libvirt connection (`virConnectOpenAuth`) as the service's own account and never passes the identity of the D-Bus caller to libvirt. The package installs a polkit rule that grants that account `org.libvirt.unix.manage` outright (`data/system/libvirt-dbus.rules.in`), so libvirt's ACL (`org.libvirt.api.<object>.<permission>`) would be evaluated for the **service account**, not for the person at the keyboard. Who may call is decided by the **D-Bus policy** `org.libvirt.conf`: only `root` and the **`libvirt` group** may send to `org.libvirt` on the system bus. Consequences:

- per-action polkit asked of our agent (`domain.start`...) **does not exist through libvirt-dbus on the system bus**;
- using it means putting the user in the `libvirt` group, which this record forbids ("the libvirt group is root");
- the table of actions and the "agent denies, then allows" VM tests of step 12 would test nothing through that transport.

libvirt's own pages confirm the naming (`org.libvirt.api.$object.$permission`, underscores become hyphens, for example `org.libvirt.api.storage-pool.search-storage-vols`; read-only operations are allowed by default, the rest denied) and that this polkit driver works on the **daemon's socket**, where `libvirtd` takes the identity from the socket peer. That is what the **own RPC client** has and libvirt-dbus lacks: it connects to `/run/libvirt/libvirt-sock` as the user and `libvirtd` asks polkit about the real user. **Proposed, now DECIDED (Decision 13):** for `qemu:///system` the own client is the transport that keeps this record's security model; libvirt-dbus stays right for `qemu:///session` (no polkit, user bus). The session first PR (step 4) is unaffected; the RPC client moved forward and the system connection uses it. **The user decided it on 2026-12-18 (Decision 13).** The ids used by the record (`org.libvirt.api.domain.start`, `.stop`, `.getattr`, `.read`, `.write`, `.save`, `.snapshot`, `.delete`) exist in libvirt's ACL table (`getattr` and `read` are the anonymous, read-only ones); their defaults are to be read from the installed `org.libvirt.api.policy` in the step 12 VM tests.

#### Licenses of the dependencies the record proposes

All are GPL-3-compatible (manifests of the registry copies were read).

| Dependency | License | In `Cargo.lock` already | Used by |
| --- | --- | --- | --- |
| `toml` 0.8.23 (the version `sysdeck-core` uses; 1.x is also in the tree) | MIT OR Apache-2.0 | yes | schema crate |
| `serde`, `serde_derive` | MIT OR Apache-2.0 | yes | schema crate |
| `quick-xml` 0.42 | MIT | yes | `sysdeck-machine-xml` |
| `sha2` 0.11 | MIT OR Apache-2.0 | yes | `sysdeck-machine-xml`, paths |
| `rustix` 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | yes (workspace dependency) | `sysdeck-machine-paths` |
| `zbus` | MIT | yes (workspace dependency) | `sysdeck-libvirt-dbus` |
| libvirt-dbus | LGPL-2.1-or-later | not linked: a separate process on the bus | runtime |
| `virt` (libvirt FFI crate) | not re-checked: rejected by the decision | no | not used |

Nothing new enters the lock file for steps 2 and 3. `toml`'s own dependencies (`winnow`, `toml_parser`, `toml_datetime`) are MIT or MIT OR Apache-2.0.

### Step 2: `sysdeck-machine-spec` (built 2026-12-18)

The crate `crates/sysdeck-machine-spec` (`serde` and `toml` 0.8.23 only, the version of `sysdeck-core`; no `unsafe`, `unwrap`/`expect`/`panic` denied outside tests, every file at most 300 lines).

- **API.** `load(bytes, &HostContext) -> Result<Loaded, SpecError>` is the one path for an import and for a file of `~/.config/sysdeck/machines` (`read_bounded` for a reader). It is `parse` (size 256 KiB, UTF-8, no control character but tab and line breaks, TOML, no date-time, depth at most 8, `schema = 1` checked first, the closed schema with `deny_unknown_fields` everywhere) then `check` (counts, unique ids, tags and MACs, boot entries that exist, bus rules, secure boot, CPU `named` model, memory 16 MiB to 4 TiB, at most 4096 virtual CPUs, paths, host devices) and gives `Loaded::Applicable` or `Loaded::Draft`. Findings carry a level (`Warn`, `Confirm`, `ConfirmPlus`) and a code for the translated text; level R is an error, not a finding.
- **Types.** Newtypes with private fields and refusing constructors: `MachineName`, `PoolName`, `VolumeName`, `NetworkName`, `InterfaceName`, `DiskId`, `ShareTag`, `CpuModel` (`[A-Za-z0-9_.-]`, stricter than this record: no name that starts with `-` or is only dots), `ByteSize` (`8GiB`, 1 byte to 1 PiB, overflow is an error), `Ranged<MIN, MAX>` (sockets, cores, threads, USB channels), `Vcpus`, `Mac`, `MacSetting`, `MachineUuid`, `PciAddress`, `UsbId`, `Sha256Hex`, `Description`, `Origin`, `HostPath`. `GuestPath` is not built: no field of the schema uses it.
- **Passthrough gate.** `Profile<H>` is generic in its host-device type. A file is read only as `Profile<HostDevice>` and checked into a `Draft`; `Draft::try_apply` is the only way to an `Applicable`, which holds a `Profile<Never>` (`Never` is an enum with no variants, so its `Vec<Never>` is empty by construction) and has no public constructor. `HOST_DEVICES_ENABLED = false`, tied by a test to the trait constant of the applied type. Compile-fail doc tests prove that `Applicable` cannot be built by hand, that `Never` has no value and that a `HostDevice` does not fit in the applied type.
- **Allow-list model.** `AllowList::new` refuses `/`, `/home`, `/etc`, `/var`, `/root`, the home itself and anything under `/dev`, `/proc` and `/sys`; `permits` needs a strict child by whole path components (`/a/bc` is not under `/a/b`); `check_share_source` refuses the roots. All lexical: `..`, `.`, empty parts and hidden characters are refused in `HostPath`. The filesystem side (symlinks, `openat2`, owners) is the later `sysdeck-machine-paths`.
- **Installation media.** `Verified::verify` (hash match) and `UserConfirmed::confirm` (non-empty origin) are the only builders of an attachable `InstallMedia`; hashing and files are not here.
- **Tests.** 44 unit tests and 41 integration tests (7 examples, 10 hostile, 3 limits, 15 rules, 5 passthrough, 1 fuzz; the example profiles `windows11`, `linux` and the hand-edited `gpu-passthrough` under `profiles/`; hostile TOML: huge, 100000 nested levels, duplicate keys, wrong types, unknown fields, control and bidi characters, `10^18 MiB`, 100000 disks, counts at the limit and one over, schema versions, date-times; passthrough both ways) and a truncation and byte-flip fuzz of the examples (about 3,000 inputs, no panic), 3 compile-fail doc tests.
- **Mutation.** `cargo mutants -p sysdeck-machine-spec --test-workspace false -j 1`: first run 272 mutants, 13 missed; those were fixed with tests, or by removing code that duplicated another check (the redundant digit-count check of `ByteSize::parse`) or an equivalent form (`|` against `^` on disjoint bits, rewritten as `from_str_radix`; the PCI address is now compared with its canonical form). Second run: 254 mutants, **205 caught, 0 missed, 49 unviable**.
- **Not done here.** The XML writer (step 3) and its `<hostdev>` second check, `Applicable` accepted by a writer, cross-checks that need libvirt (firmware and `swtpm` present, bus per domain capabilities: `tpm_needs_swtpm` is only a warning), the check of a template against its own rules, the review screen, `GuestPath`.

### Step 3: `sysdeck-machine-xml` (built 2026-12-18)

The crate `crates/sysdeck-machine-xml` (`quick-xml` 0.42 without features, MIT, already in `Cargo.lock` through other crates, so nothing new enters the lock file; and `sysdeck-machine-spec`; no `unsafe`, `unwrap`/`expect`/`panic` denied outside tests, every file at most 300 lines).

- **Writer.** `to_xml(&Applicable, home: &HostPath) -> Result<String, XmlError>`. The parameter type is the gate: a `Draft` (any profile with `host_devices`) cannot reach it. Written with the writer of `quick-xml` (names are literals of the crate, every value escaped by the library, no string joining). Not in the XML by design: `connection`, `autostart`, `template` (it only picks the clock: `localtime` for `windows11`), the `sha256` of an image. A new disk is written as the volume libvirt will make in its pool, named `<machine>-<disk id>.<ext>`; the driver format follows the name (`.qcow2`, else `raw`, never probed). The spice clipboard is `copypaste='no'` unless the profile turns it on, and `filetransfer` is always off. The `nvme` bus is refused earlier, by the validator of the spec crate (Decision 14).
- **Second check.** `verify(&str)` reads the produced text back with the bounded parser and refuses any `<hostdev>`, any namespace (so the whole `qemu` one and `<qemu:commandline>`), `script`, `hook`, `seclabel`, `launchSecurity`, `sysinfo`, every `metadata` except the one sysdeck element (Decision 18), `ethernet` cards, disks of type `block` and `<source dev='/dev/...'>`. `to_xml` runs it on its own output.
- **Reader.** `read_domain(&[u8]) -> Result<ReadDomain, XmlError>` gives `profile` (a `Profile<HostDevice>` with no host devices, to be given to `check` like any other), `unmapped` (every element or attribute not carried, by path, repeated siblings numbered) and `locked` (`LockReason`: `QemuNamespace`, `Hostdev`, `BlockDisk`, `SeclabelNone`, `LaunchSecurity`, `LockedMemory`, `Script`, `EthernetCard`, `HostCharDevice`, `ExposedGraphics`, each with the key of its translated text). The scan for locks runs on the whole document before anything is consumed, so a locking element inside an unmapped one still locks. A device that does not fit the schema is left whole in `unmapped`, never half-mapped. `currentMemory` is carried only when equal to `memory`. (Superseded by Decision 18: the template is read from the sysdeck `<metadata>`, no clock heuristic.) Any `<hostdev>` locks (the schema holds host devices only as a `Draft`, and the reader does not map them).
- **Bounds.** 1 MiB, depth 32, 10,000 elements, 64 attributes per element and 50,000 in all, names 128 bytes, attribute values 8 KiB, text 64 KiB per element. `<!DOCTYPE>` refused (so no entity is ever defined and none is external), processing instructions refused, entities other than the five predefined and character references refused (and a reference is resolved once), CDATA is text, invalid UTF-8, control and bidirectional characters (also through `&#...;`) refused.
- **Tests.** Unit and integration: golden files for `windows11` and `linux` (`UPDATE_GOLDEN=1` rewrites them), a profile that uses every switch of the schema, profile to XML to profile to XML as a fixed point, no `<hostdev>`, `qemu:`, `xmlns`, hook or script in any example, the same for the `gpu-passthrough` example being a `Draft`, hostile XML (billion laughs, external entity, DTD, huge attributes, depth 100,000, 10 MiB, CDATA, comments, invalid UTF-8, control characters, truncation and byte-flip fuzz of the examples), a live-style libvirt domain with its noise, each lock rule and its look-alikes, each bound exactly at the limit and one over.
- **Mutation.** `cargo mutants -p sysdeck-machine-xml --test-workspace false -j 1 --timeout 90` (copy and `TMPDIR` on disk): first run 379 mutants, 21 missed; the misses showed a real bug (a `<model>` of a `host-model` CPU was consumed and silently dropped instead of listed), bounds that the tests derived from the same constants, an exact-match rule with six clauses, and the `code()` keys; all fixed with tests. Final run: 377 mutants, **350 caught, 0 missed, 27 unviable**.
- **Not done here.** The TOML text of an export (the spec crate has no `Serialize` yet: step 15 builds the export on `ReadDomain`, which already carries the list of what it cannot represent), mapping of PCI and USB `<hostdev>` into `host_devices`, `Hypervisor` calls, the `<metadata>` of the origin of an ISO (the writer writes none; `metadata` is refused in its output until the schema defines it), `nvme` disks, Hyper-V enlightenments for Windows guests, validation against libvirt's own RelaxNG schemas (a test with `virt-xml-validate` needs libvirt in the VM tests of step 10).

### Step 4: `sysdeck-libvirt` (built 2026-12-18)

The crate `crates/sysdeck-libvirt` (`sha2` 0.11, MIT OR Apache-2.0, already in the lock, and `sysdeck-machine-spec` for `Connection`; no `unsafe`, `unwrap`/`expect`/`panic` denied outside the test-support module `contract`, files at most 300 lines).

- **Decisions taken here (not in the record before).** (1) **The trait is blocking** (`Send + Sync`, methods return `Result<_, HvError>`); the panel runs it in a job, and `zbus`'s blocking API and a plain socket both fit. (2) **The trait grows with the steps, and each new call is in the contract before a transport writes it:** step 4 has `connection`, `capabilities`, `list_domains`, `domain_xml(uuid, XmlKind)` and `domain_stats`; lifecycle with pinning comes with step 7, networks, pools, volumes and snapshots with steps 11 and 13, the console with step 14. (3) **`XmlKind` is `Inactive` or `Live`; there is no `Secure`**, so asking for a VNC password is not expressible. (4) **`sanitize` is the crate's own** (controls to U+FFFD, bidi and zero-width removed, cut by characters): a second user of the function of `sysdeck-ipp` has appeared, but that one cuts by display columns and lives in another agent's crate, so moving both into one shared crate is left for a PR of its own. (5) **`Capabilities { console, bulk_stats }`** is how a transport says what it lacks; the fake says no console.
- **Types.** `DomainUuid` (u128, nil refused, `8-4-4-4-12` either case), `DomainState` (libvirt's codes 0-7, anything else is `Malformed`), `DomainInfo` (built only by `new`: 1 to 4096 vCPUs, memory above 0 and at most 4 TiB, the name sanitized and cut to 256 characters), `DomainStats` (the counters of the bulk stats), `DomainXml` (at most 1 MiB, UTF-8, no NUL; `hash()` is the SHA-256 of the text that the pin will use), `HvError` (`Unavailable`, `NotFound`, `Denied`, `Unsupported`, `Malformed`, `TooMany`, `TooLarge`, `Failed`; each has a key for the translated message).
- **`wire`: one place where a raw reply becomes a checked value.** `RawDomain` and `RawStats` are what a transport reads; `wire::domains` and `wire::stats` check the count (500) **before** reading an element, convert, reject a repeated uuid, fail the whole list on one bad element and sort by uuid. libvirt-dbus, the RPC client and the fake all call them, so what a malformed reply turns into cannot drift.
- **Contract suite.** `contract::Harness` (start a backend that serves a `World`, start one that is absent, the hypervisor, the calls the backend saw, change the world behind the panel's back) and the macro `hypervisor_contract!(Harness)`, which makes one test per case: the list (every field, sorted and stable, empty, hostile names, exactly 500 and 501, each bad reply, the connection), an absent service (`Unavailable` for every read and no call reached the backend), the XML (inactive against live, unknown and undefined uuid is `NotFound`, the hash follows an edit, 1 MiB exactly against one over, NUL and bad UTF-8), the stats (per domain, bad replies) and that reads make exactly the calls asked. The fake runs it in `tests/contract_fake.rs`.
- **Tests.** 51: unit tests of every type and bound at the limit and one over, and the 17 cases of the suite against the fake.
- **Mutation.** `cargo mutants -p sysdeck-libvirt --test-workspace false -j 1`: 155 mutants, 91 caught, 24 unviable, 40 missed at the first run, all of them in the bounds written as products (fixed by a test of their values) or in `contract/` and in the sample data of `world.rs`; those two are **excluded** in `.cargo/mutants.toml` with a reason: a case of the suite replaced by `()` passes by itself, and the suite is judged by mutating each **transport** against it (steps 5 and 9).
- **Not done here.** Lifecycle and pinning (step 7), networks, pools, volumes, snapshots, the console, the table of polkit actions.

### Step 5: `sysdeck-libvirt-dbus` (built 2026-12-18)

The crate `crates/sysdeck-libvirt-dbus` (`zbus` 6.5, MIT, a workspace dependency; no `unsafe`, `unwrap`/`expect`/`panic` denied outside tests, files at most 300 lines). `DbusHypervisor::session()` talks to `org.libvirt` on the session bus, `DbusHypervisor::on(connection)` to any bus (the tests').

- **zbus 6 has no blocking API**, so each call of the blocking trait runs under `zbus::block_on` (its own thread runs the connection). The panel calls the trait from `spawn_blocking`, never from a task that draws.
- **Read operations, from the interface files of libvirt-dbus `master`** (`org.libvirt.Connect.xml`, `org.libvirt.Domain.xml`, read through the GitLab raw URLs): `list_domains` is `Connect.ListDomains(0)` and, for each object path, `Properties.GetAll("org.libvirt.Domain")` (`UUID`, `Name`, `Autostart`, `Persistent`), `Domain.GetState(0)` and `Domain.GetStats(vcpu|balloon, 0)` (`vcpu.maximum`, `balloon.maximum`: libvirt-dbus has **no `GetInfo`** and no max-memory call, so the size comes from the stats groups). `domain_xml` is `Connect.DomainLookupByUUID(uuid)` then `Domain.GetXMLDesc(flags)` with `VIR_DOMAIN_XML_INACTIVE` (2) or none; flag 1, `SECURE`, is never sent. `domain_stats` is `ListDomains(1)` (active only) and `GetStats(cpu|balloon|interface|block, 0)` per domain, whose `block.N.rd.bytes` and the like are summed (saturating). **`GetAllDomainStats` is not used:** its record shape (`a(sa{sv})`, which string is the first) is not stated in the interface file, so `bulk_stats` is false until step 10 reads a real one. The decision to ask one domain at a time costs `3N+1` calls for a list; for 500 domains on a session bus that is acceptable and is bounded.
- **Bounds.** The count of the answer of `ListDomains` is checked before any domain is asked about (a test counts the reads of the fake: zero for 501). A dictionary of more than 4096 keys is `TooMany`. The object path of a domain must start with `/org/libvirt/QEMU/domain/`: anything else is `Malformed` and is never called. The size of a D-Bus message is bounded by the bus daemon (128 MiB by default), and zbus decodes it before this code sees it: **the bound of the count happens after the decode of the list of paths**, which a hostile `org.libvirt` could make large; the real service is libvirt-dbus under the same user, so this is the residual risk, said here.
- **Errors, one map for all** (`errors.rs`): `ServiceUnknown` and `NameHasNoOwner` are `Unavailable(NotInstalled)`; `NoReply`, `Disconnected`, `TimedOut`, `IOError`, `Spawn.*` and a broken socket are `Unavailable(NotRunning)`; `AccessDenied`, `AuthFailed` and polkit's `NotAuthorized` are `Denied`; `org.libvirt.Error` with a text that says "not found" is `NotFound` and with "access denied" or "not authorized" is `Denied`; anything else is `Failed` with the text sanitized and cut. **Unverified:** the exact error names and texts of the real libvirt-dbus (it may use names under `org.libvirt.Error.*`); the VM test of step 10 must read the real ones and the map be fixed to them.
- **The contract.** The suite grew with this PR: `Harness` declares `CARRIES_RAW_BYTES` (a D-Bus string cannot hold a NUL or bad UTF-8, so only the RPC client is asked for those) and `CONNECTIONS` (libvirt-dbus serves the session one only); the stats are for **active** domains, as libvirt's `ListDomains` filter says (the fake did the same wrongly for every domain before), and the counters of a domain come under the uuid of that domain. The fake `org.libvirt` (`tests/support/service.rs`, zbus `interface` objects on a `PrivateBus`, one domain object each, an error of the name `org.libvirt.Error`) serves a `World` and records the calls; 18 cases of the suite run through the real client.
- **Tests.** Unit tests of the error map, the dictionary readers (each key, each type, the bound of keys, the sums) and the path check, the contract suite against the fake service, and two of this transport (the connection and the absence of a console; a list over the bound reads no domain).
- **Mutation.** `cargo mutants -p sysdeck-libvirt-dbus --test-workspace false -j 1`: 63 mutants, 42 caught, 16 unviable, 5 missed at the first run: four `|` of disjoint bits of the `GetStats` groups (now written as the numbers 12 and 54, with the bits in a comment) and the default of `connection()`, which is `Session` (excluded, with the reason).
- **Not done here.** The connection through `qemu:///system`, events (signals), any call that changes something, and the checks against a real libvirt-dbus (step 10).

### Round 2 (built 2026-12-18)

- **`nvme` refused (Decision 14).** `DiskBus` is `Virtio`, `Sata`, `Scsi`; a profile with `bus = "nvme"` fails to parse (`SpecError::Toml`, the message names `nvme` and the three allowed buses). The two `nvme` rules of `check` (q35, no CD-ROM) and `XmlError::Unsupported` went with it, and the `gpu-passthrough` example now uses `virtio`. Test: `the_nvme_bus_is_refused_and_the_error_names_it_and_the_allowed_buses`.
- **Explicit metadata (Decision 18).** The template is written as `<metadata><sysdeck:machine xmlns:sysdeck="https://sysdeck.dev/ns/machine/1" template="windows11|linux"/></metadata>` after `<description>`, only when the profile has a template (`sysdeck_machine_xml::METADATA_NAMESPACE`, module `metadata`). The element is exact: this prefix, this URI, only `template`, no children, no text. `verify` allows exactly that one element, alone in the one `<metadata>` of the domain, and still refuses every other `<metadata>`, every other namespace and `qemu:`. The reader takes the template only from it (the clock heuristic is gone: a `localtime` clock tells nothing). The reader does not lock foreign namespaces (a `libosinfo` element is only listed as unmapped, as before); anything that names the sysdeck namespace but is not exactly that element (a second one, another URI or prefix with the same URI, another place, extra attributes or children, a bad or oversized template) locks the machine with `LockReason::SysdeckMetadata` (`machines.lock.sysdeck_metadata`). Tests: unit tests of the matcher with 22 look-alikes, `verify` cases, the integration file `tests/metadata.rs` (round trip, no clock inference, duplicates, wrong URI, same prefix with another URI, same URI with another prefix, a huge value, unknown attributes, DTD and entities, character references, foreign metadata) and the golden files.
- **Not done (needs the user).** The origin and hash note of an ISO (Decision 10) is not in `<metadata>`: the profile has no origin field (`Origin` lives only in `UserConfirmed`, a runtime state), and the reader names disks by their target (`vda`), not by the profile id, so a hash could not be matched back to its disk without changing either. The `sha256` of a CD-ROM stays out of the XML as before.
- **Mutation.** `cargo mutants -p sysdeck-machine-spec` on `check.rs` and `device.rs` (the nvme PR): 31 mutants, 29 caught, 2 unviable, 0 missed. `cargo mutants -p sysdeck-machine-xml` on the files of the metadata PR (`metadata.rs`, `verify.rs`, `reader/sysdeck.rs`, `reader/lock.rs`, `reader/hardware.rs`, `reader/mod.rs`, `writer/metadata.rs`, `writer/mod.rs`): 192 mutants, 174 caught, 17 unviable, 1 missed at the first run (`&&` to `||` in the matcher, which the parser's refusal of repeated attributes hid); the matcher now refuses a repeated attribute itself and a unit test builds the node by hand, the re-run of `metadata.rs`: 49 mutants, 46 caught, 3 unviable, 0 missed.

### Step 6: `sysdeck-machines`, the read-only panel (built 2026-12-18)

The crate `crates/sysdeck-machines` (`pub fn panel()`, id `machines`, an optional dependency and the feature `machines` of the shell, one line in `registry.rs`, own `locales/` in en-US and es-ES with the same keys, tested). It depends on the `Hypervisor` trait: its tests run against `FakeHypervisor`; the product builds `DbusHypervisor::session()`.

- **What it shows.** The machines of the session connection: name, state (coloured), vCPUs, memory (`2 GiB`, `1.5 GiB`), and the flags `autostart` and `transient`. `Enter` opens the detail of the chosen machine under the list (`Enter` again closes it; while it is open it follows the cursor): machine type, firmware, CPU (sockets x cores x threads and mode), memory, boot order, video, graphics, each disk and network card. The detail is read from the **inactive XML** (`domain_xml(uuid, Inactive)`) by `sysdeck-machine-xml`'s bounded reader, never edited: it also says **why a machine is locked** (the translated text of each `LockReason`) and how many elements of the XML it does not show. An XML that does not fit is "could not be read", not an error of the list.
- **Not there, not running.** One translated message and no table: `libvirt-dbus is not installed` (no `org.libvirt` on the session bus and not activatable), `libvirt is not running`, not allowed, the sanitized text of a failure of libvirt, or "could not be read". The panel starts no unit.
- **The cursor is a uuid.** The chosen machine is kept by uuid, so a list that changes under the cursor (every 5 seconds while the panel is shown) keeps it on the same machine, and goes to the first one, closing the detail, if it was undefined. A detail that arrives for another machine than the open one is dropped.
- **Jobs.** `Request::List` is polled every 5 seconds while the panel is on screen (`Outbox::rest`, `when_shown`), `Request::Detail(uuid)` is asked on `Enter`, on moving with the detail open and on `r`; the blocking hypervisor runs under `spawn_blocking`.
- **The connection is lazy.** `DbusHypervisor::session()` no longer connects when it is made: building the panel at start never blocks, and the first call connects (a bus that is not there is `Unavailable(NotRunning)`). It also gained `at(address)` for a private bus.
- **The icon.** The font has no free glyph and a test fails for one that nobody uses, so a new one was drawn: `U+F2D2`, a window inside a window (`tools/icon-font/icons_machines.py`, the font rebuilt). **Found:** `crates/sysdeck-canvas/tests/icon_font.rs` already fails on `main` for `U+F02F` (printing), `U+F15B` (MIME) and `U+F8FF`, which have no drawing; not touched here (other modules).
- **Tests.** 46: the text helpers, the detail (a plain domain, an unreadable one, a locked one with `hostdev`), the work (list, detail, not found, absent), the jobs (one answer, polling only while shown, ends when the panel is gone), the panel (cursor, pages, focus, follow, stale replies, list changes, `r`), the drawing (columns, flags row by row, the highlight, hostile name, every way of not being there, the detail, locked), the catalogs and the keys of every state and lock reason.
- **Mutation.** See the PR.
- **Not done here.** Any action (step 7), the system connection (steps 9 to 12), the `sysdeck-machinesd` indicator.
