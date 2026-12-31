# Installing sysdeck outside NixOS

`nix/module.nix` is how NixOS installs sysdeck. This folder does the same for the rest: the
programs, and everything the services need (their users, D-Bus policy and activation files,
systemd units, udev rules and the polkit actions). `Makefile` is the one place that knows where
each file goes; the RPM runs it too, so what is tried by hand is what the package installs.

| What | Where it goes |
| --- | --- |
| `sysdeck` (the dashboard) | `/usr/bin` |
| the eight services and the scripts of the udev rules | `/usr/libexec/sysdeck/` |
| `sysdeckd`, `sysdeck-signalsd`, `sysdeck-priorityd`, `sysdeck-powerd`, `sysdeck-fand`, `sysdeck-gpud`, `sysdeck-repod`, `sysdeck-groupd`, `sysdeck-ufwd`, `sysdeck-zfsd`, `sysdeck-sysctld`, `sysdeck-selinuxd`, `sysdeck-logindd`, `sysdeck-netd`, `sysdeck-backupd` units (and the sockets of `sysdeck-ufw-run`, of the six classes of `sysdeck-zfs-run`, of the two classes of `sysdeck-backup-run`, of the class that copies, `sysdeck-backup-capture`, of the runs of `sysdeck-backup-cycle` and of the unit that freezes the libvirt guests, `sysdeck-backup-guest-run`) | `/usr/lib/systemd/system/` |
| D-Bus policy and activation file of each service | `/usr/share/dbus-1/system.d/`, `system-services/` |
| one user and group for each service | `/usr/lib/sysusers.d/sysdeck.conf` |
| runtime folders, lock files and the folders of the backups; the one file each that `sysdeck-sysctld` and `sysdeck-logindd` write, made empty and for root alone. No service is given a file of the system here | `/usr/lib/tmpfiles.d/sysdeck.conf` |
| `sysdeck-grant`, the tool with which root gives a service the files it writes | `/usr/bin` |
| the rules of each grant (`groupd`, `repod`, `netd`, `selinuxd`, `sysctld`, `logindd`), which nothing reads until root says so | `/usr/share/sysdeck/grants/` |
| write access of each service to the few files it sets | `/usr/lib/udev/rules.d/70-sysdeck.rules` |
| polkit actions (`org.sysdeck.*`) | `/usr/share/polkit-1/actions/` |

No service is enabled: D-Bus starts each one the first time the dashboard calls it, and polkit
decides, for every call, who may do what.

## Giving a service the files it writes

Nine services write files of the system, and **none is given them when the package is installed**
(`docs/design/security-audit.md`, M13): a machine where nobody uses a panel has no file of `/etc`
that the user of its service may write. Root gives the files of one service when it is wanted:

```sh
sudo sysdeck-grant list             # each grant, and whether it is on
sudo sysdeck-grant enable groupd    # gives sysdeck-groupd its files, now and at every boot
sudo sysdeck-grant disable groupd   # takes them away and puts the files back as they were
```

| Grant | Service | What its group may write | Panel |
| --- | --- | --- | --- |
| `groupd` | `sysdeck-groupd` | `/etc/group`, `/etc/gshadow` | Users (groups) |
| `repod` | `sysdeck-repod` | the folders and the files of the repositories of dnf and apt, and their keys | Packages (repositories) |
| `netd` | `sysdeck-netd` | `/etc/netplan` and its `*.yaml` | Network (netplan) |
| `selinuxd` | `sysdeck-selinuxd` | `enforce`, `commit_pending_bools` and the booleans of selinuxfs | Security (SELinux) |
| `sysctld` | `sysdeck-sysctld` | `/etc/sysctl.d/90-sysdeck.conf` | Kernel settings |
| `logindd` | `sysdeck-logindd` | `/etc/systemd/logind.conf.d/90-sysdeck.conf` | Power (lid and idle) |
| `powerd` | `sysdeck-powerd` | in `/sys`: the governor and boost of the CPU, the platform profile, `power/control` of USB devices, the link power of SATA, the charge of a battery | Power (profiles, savings, charge) |
| `fand` | `sysdeck-fand` | in `/sys`: the `pwm` files of the fans | Sensors (fans) |
| `gpud` | `sysdeck-gpud` | in `/sys`: `power1_cap` of a graphics card | Sensors (power limit) |

The last three are files of devices, which udev gives as they appear: their grant has no rules,
its copy in `/etc/tmpfiles.d` is the sign that it is on, the scripts of udev give the files only
then (and take them back otherwise), and `enable` and `disable` have `udevadm trigger` run those
rules at once.

A panel whose service was not given its files says so, with the command: the service tries, the
write is refused, and it answers with an error of its own name (`org.sysdeck.<Service>1.Error.NotGranted`).

- **`enable NAME`** writes down the owner, the group and the mode of every path the grant gives
  (`/var/lib/sysdeck/grants/NAME.before`, root's alone), copies the rules of the grant to
  `/etc/tmpfiles.d/sysdeck-NAME.conf`, so that systemd applies them again at every boot (selinuxfs
  loses its modes at each one), and runs `systemd-tmpfiles --create` on that one file. If
  `systemd-tmpfiles` fails, the grant is taken away again.
- **`disable NAME`** removes that file and puts each path back as it was written down. A path
  with no record that the group of the service holds (a repository the service added since) goes
  back to root's group and loses the group's right to write.
- Both can be run again. The name is one of a closed list, never a path; nothing is reached
  through a symbolic link; and what is changed is the file that was opened and looked at.
- `make uninstall` and the removal of a package run `disable` for every grant before the tool goes.

**Upgrading from a package that gave everything at install.** Nothing is taken away by the
upgrade: the files keep the group they had, and the services keep working. `sysdeck-grant list`
says `on, from before` for such a grant. `enable NAME` makes it one of this package (it is
applied again at each boot); `disable NAME` takes it away, to root's group and with no right to
write for the group, since there is no record of how the file was (on Debian `/etc/gshadow`
belonged to the group `shadow`: give it back with `chgrp shadow /etc/gshadow`). Two things do
change with no command: the grant of `selinuxd` is gone at the next boot, because selinuxfs is
made again at each one and nothing applies the rules any more, and a repository file that another
package replaces is no longer given to `sysdeck-repod` again unless its grant is on. And the files
of `/sys` of `powerd`, `fand` and `gpud` are taken back by the upgrade itself (it runs the rules of
udev again): those three panels stop writing until root runs `sysdeck-grant enable` for them.

NixOS does not use the tool: each service is an option of the module, and the module writes the
rules of a service when its option is on.

## By hand (to try it)

```sh
cargo build --release --locked -p sysdeck -p sysdeckd -p sysdeck-signalsd \
    -p sysdeck-priorityd -p sysdeck-powerd -p sysdeck-fand -p sysdeck-gpud \
    -p sysdeck-repod -p sysdeck-groupd -p sysdeck-ufwd -p sysdeck-zfsd -p sysdeck-sysctld -p sysdeck-logindd -p sysdeck-netd -p sysdeck-selinuxd -p sysdeck-backupd -p sysdeck-backup-cycle -p sysdeck-backup-lvm -p sysdeck-backup-zfs-run -p sysdeck-backup-btrfs-run -p sysdeck-backup-guest-run -p sysdeck-backup-capture -p sysdeck-backup-custody -p sysdeck-backup-schedule -p sysdeck-grant
sudo make -C packaging install
sudo make -C packaging activate     # users, udev (also for what is already there), systemd, the bus
sudo sysdeck-grant enable groupd    # only for the panels that are wanted: see above
sysdeck
```

`sudo make -C packaging uninstall` takes the files away again (the users stay: `userdel` them).
`make -C packaging install DESTDIR=/some/folder` installs into a folder, to look at what it makes.

## As an RPM (AlmaLinux, Fedora, RHEL)

```sh
sudo dnf install rpm-build cargo rust gcc make clang clang-devel pkgconf-pkg-config \
    kernel-headers glibc-devel systemd-rpm-macros
packaging/rpm/make-sources.sh                 # needs the network: the crates are fetched once
rpmbuild -ba packaging/rpm/sysdeck.spec       # needs none: it builds from the two tarballs
sudo dnf install ~/rpmbuild/RPMS/x86_64/sysdeck-*.rpm
```

The build is **offline** (`cargo build --offline`, as `mock` and `koji` do): the crates are in the
second tarball, made by `cargo vendor`. `vendor/` in this repository is `rustables` patched by us
and is not part of it.

## As a .deb (Debian, Ubuntu)

With Docker, from any distribution; the package is left in `target/deb`:

```sh
packaging/deb/docker-deb.sh                  # Debian 12 and newer
packaging/deb/docker-deb.sh ubuntu:24.04     # Ubuntu 24.04 and newer
sudo apt install ./target/deb/sysdeck_*.deb
```

Without Docker, on a Debian or Ubuntu with rustup, `packaging/deb/make-deb.sh` builds it (the
packages it needs are listed at its top). Either way the package needs the C library of the
release it was built on, or a newer one.

## As an Arch package (Arch, Manjaro, EndeavourOS, CachyOS)

From a checkout, as a normal user:

```sh
sudo pacman -S --needed base-devel git
cd packaging/arch && makepkg -si
```

The services go in `/usr/lib/sysdeck`. What each panel needs is listed as an optional dependency;
`pacman -Qi sysdeck` shows them, and PackageKit and NetworkManager have to be installed for the
package and network panels. With pacman, sysdeck only updates the whole system and only looks at
repositories (see `AGENTS.md`). **Not tried on Arch yet.**

## Seeing that the services work

To try the packages in a real distribution, under its policy (the profiles of AppArmor in enforce on
Debian, SELinux enforcing on AlmaLinux), in machines that are thrown away: `packaging/vmtest/run.sh
debian` and `packaging/vmtest/run.sh almalinux` (see `packaging/vmtest/README.md`; it needs docker
and KVM, and is run by hand). On a machine where sysdeck is installed:

```sh
busctl --system list | grep org.sysdeck          # the names, once a service has been called
systemctl status sysdeckd                        # started by D-Bus on the first call
journalctl -u sysdeckd -u sysdeck-powerd -b      # why one did not
getent passwd sysdeckd sysdeck-power             # the users exist
ls -l /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor   # group sysdeck-power, g+w
```

## SELinux

The services are not confined by a policy of their own: systemd runs them as
`unconfined_service_t`, which is what any service without a policy gets, so they are not expected
to be denied. The udev scripts run as `udev_t` and change the group of files in `/sys`. If
something does not work, look first at `sudo ausearch -m avc -ts recent`, and try once with
`sudo setenforce 0` to be sure it is SELinux. A policy of our own, with each service confined to
what it needs, is the next step; it is not here yet.

## Keeping it in step

The same facts are written twice: in `nix/module.nix` and here (a unit's capabilities, the files a
udev rule gives away, the D-Bus names), except for `sysdeck-repod`, `sysdeck-groupd`, `sysdeck-ufwd`, `sysdeck-zfsd`, `sysdeck-sysctld`, `sysdeck-logindd` and `sysdeck-selinuxd`, which
NixOS leaves out because repositories and groups are declared in `configuration.nix`. A change to
one has to be made to the other. The names of the buses and users also live in
`sysdeck_core::wire`, which is what the code uses.

### The class that copies a snapshot (backups)

`sysdeck-backup-capture` has its own user (`sysdeck-backup-capture`) and one capability, `CAP_DAC_READ_SEARCH`. It writes only the folder of the repository (`make install REPOSITORY=<folder>`, default `/var/lib/sysdeck-backup-repository`) and reads, from root's files: `/etc/sysdeck/backup-repository` (one line, that folder), `/etc/sysdeck/backup-repository-key.cred` (the key, **sealed** to this machine with `systemd-creds` and loaded with `LoadCredentialEncrypted=`), `/etc/sysdeck/backup-repository-pin` (the id of the one repository it may write to) and `/etc/sysdeck/backup-recovery-confirmed` (the record that the recovery key was confirmed for that repository: **without it neither the class nor the round starts**) and `/etc/sysdeck/backup-volumes` (`vg/lv /path` for each volume: the path a volume is recorded under) and, optionally, `/etc/sysdeck/backup-exclude` (what a copy leaves out besides `/nix/store`, `/var/cache`, `/tmp` and `/var/tmp`: `<vg/lv or *>: <pattern>`; a file that is wrong stops the copy). **Put the key in custody once, as root, at a terminal: `sysdeck-backup-custody setup`** makes the key, seals it (to the TPM2 on PCR 7 if there is one, to the key of the host if not), makes and pins the repository, and shows the recovery key once and asks for two of its groups; for a repository that has its key in a file, `sysdeck-backup-custody seal`, which removes the file last; `sysdeck-backup-custody status` says where it stands. A run copies only if it is installed with `make install CAPTURE='--capture /run/sysdeck-backup-capture.sock'`; without it a run is a trial that copies nothing.

### Maintenance of the repository (backups)

`sysdeck-backup-maintain.service` is one round, started by root (`systemctl start sysdeck-backup-maintain`; `sysdeck-backup-maintain.timer` starts it every week, with no "is it due": a round that finds the repository held by a copy ends 75, which is a success): it settles the snapshots of copies that lost something, forgets what `/etc/sysdeck/backup-retention` says, prunes what no snapshot uses and what a killed copy left, and checks. It runs as the user of the repository with **no capability**. The file is optional and strict: `last=`, `daily=`, `weekly=`, `monthly=`, `yearly=` (counts up to 1000, at least one not zero) and `check_percent=` (0 to 100, the share of the data a check reads); with no file nothing is forgotten. A round that finds the repository held by a copy ends with 75 and the unit counts that as success: the next one does it.

### The calendar of the backups

`sysdeck-backup-scheduled.timer` starts `sysdeck-backup-scheduled.service` every hour (`Persistent=true`, so a machine that was off is looked at when it is on). The unit is `ConditionACPower=true` (on battery nothing starts; a copy that began on AC is not stopped when the cable is pulled), runs as the user of the driver with **no capability** and reads no repository: for each volume of `/etc/sysdeck/backup-volumes` that is due it asks the class that copies whether the destination is there (`probe`) and only then asks the driver for a run, one volume at a time. It ends 0 when nothing failed (a disk that is away and a copy that is not due are not failures), 1 when something did (another repository in the place of the pinned one, a run that failed), which `systemctl --failed` shows, and 2 when the list or the profile cannot be used. What it and the runs remember is in `/var/lib/sysdeck-backup` (`StateDirectory=`). `/etc/sysdeck/backup-schedule` is optional: `interval_hours` (default 24), `max_age_hours` and `retry_hours` (default 6). `make install` puts the program, the service and the two timers in place; **enable them** with `systemctl enable --now sysdeck-backup-scheduled.timer sysdeck-backup-maintain.timer` (the NixOS module does it).

### Freezing the libvirt guests of the backups

`sysdeck-backup-guest-run.socket` and `sysdeck-backup-guest-run@.service` freeze the machines of `/etc/sysdeck/backup-guests` around a snapshot. They are installed and do nothing until two things are done by hand, because what a connection to libvirt is worth is a setting of the machine and not of this package:

1. libvirt is told to ask polkit about each call: `access_drivers = [ "polkit" ]` in `/etc/libvirt/libvirtd.conf`, and in `/etc/libvirt/virtqemud.conf` where the daemons are the split ones, and the daemon is started again. Without that line a connection for writing may do anything to any machine. The unit reads those files before it serves, as root with no capability (AlmaLinux keeps them `0600`), and serves nothing while the line is missing (it says so in the journal).
2. `/usr/share/doc/sysdeck/polkit-backup-guest.rules.example` is copied to `/etc/polkit-1/rules.d/61-sysdeck-backup-guest.rules` with the uuids of those machines in its list. No rule for that user is installed otherwise.
3. Where the daemons are the split ones (AlmaLinux and Fedora), the program speaks to `/run/libvirt/libvirt-sock` and `libvirt-sock-ro`, which are the sockets of the proxy: `libvirt-daemon-proxy` is installed and `systemctl enable --now virtproxyd.socket virtproxyd-ro.socket`. Debian, with the one daemon, has them already.

Tried on Debian 13 and AlmaLinux 10 with libvirt as they ship it, under AppArmor and SELinux (`packaging/vmtest`, check `libvirt`): before these steps its user cannot even connect and the unit serves nothing; after them the unit serves and reads a machine, and its user still cannot define one. A freeze of a running guest there was not tried (`nix/tests/backups-guest.nix` does it on NixOS).

### The restore of the backups

`sysdeck-backup-run-restore.socket` and `sysdeck-backup-run-restore@.service` are the class that gives a restore to a person. It runs as `sysdeck-backup-capture` (it holds the key) with **one capability, `CAP_CHOWN`**, and nothing else: it writes in a folder of its own, `/var/lib/sysdeck-backup-restore` (made by the unit, `0711`), moves it shut to `<uid>/<run>` and gives it to the person from the leaves up, the folder itself last. It is not a part of a run, and the service of the bus (R4) is the only one that may connect (`SocketGroup=sysdeck-backupd`, `0660`: the group of the user of the service, which the user of the runs is not in): **who a restore is for is a number that the service takes from the bus and polkit**, and the class checks it again (a person, `1000` to `59999`, never the user that runs it). `ReadWritePaths=` has the repository because the library keeps there the lock that says a restore is reading, so that a prune does not take what is being read. A restore that was killed while it was given leaves a shut folder under `<uid>/` that only root can take.
