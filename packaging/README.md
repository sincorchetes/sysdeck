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
| write access of `sysdeck-repod` and `sysdeck-groupd` to the files they manage | `/usr/lib/tmpfiles.d/sysdeck.conf` |
| write access of each service to the few files it sets | `/usr/lib/udev/rules.d/70-sysdeck.rules` |
| polkit actions (`org.sysdeck.*`) | `/usr/share/polkit-1/actions/` |

No service is enabled: D-Bus starts each one the first time the dashboard calls it, and polkit
decides, for every call, who may do what.

## By hand (to try it)

```sh
cargo build --release --locked -p sysdeck -p sysdeckd -p sysdeck-signalsd \
    -p sysdeck-priorityd -p sysdeck-powerd -p sysdeck-fand -p sysdeck-gpud \
    -p sysdeck-repod -p sysdeck-groupd -p sysdeck-ufwd -p sysdeck-zfsd -p sysdeck-sysctld -p sysdeck-logindd -p sysdeck-netd -p sysdeck-selinuxd -p sysdeck-backupd -p sysdeck-backup-cycle -p sysdeck-backup-lvm -p sysdeck-backup-zfs-run -p sysdeck-backup-btrfs-run -p sysdeck-backup-guest-run -p sysdeck-backup-capture -p sysdeck-backup-custody -p sysdeck-backup-schedule
sudo make -C packaging install
sudo make -C packaging activate     # users, udev (also for what is already there), systemd, the bus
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

1. libvirt is told to ask polkit about each call: `access_drivers = [ "polkit" ]` in `/etc/libvirt/libvirtd.conf`, and in `/etc/libvirt/virtqemud.conf` where the daemons are the split ones, and the daemon is started again. Without that line a connection for writing may do anything to any machine. The program reads those files and serves nothing while the line is missing (it says so in the journal).
2. `/usr/share/doc/sysdeck/polkit-backup-guest.rules.example` is copied to `/etc/polkit-1/rules.d/61-sysdeck-backup-guest.rules` with the uuids of those machines in its list. No rule for that user is installed otherwise.

### The restore of the backups

`sysdeck-backup-run-restore.socket` and `sysdeck-backup-run-restore@.service` are the class that gives a restore to a person. It runs as `sysdeck-backup-capture` (it holds the key) with **one capability, `CAP_CHOWN`**, and nothing else: it writes in a folder of its own, `/var/lib/sysdeck-backup-restore` (made by the unit, `0711`), moves it shut to `<uid>/<run>` and gives it to the person from the leaves up, the folder itself last. It is not a part of a run, and the service of the bus (R4) is the only one that may connect (`SocketGroup=sysdeck-backupd`, `0660`: the group of the user of the service, which the user of the runs is not in): **who a restore is for is a number that the service takes from the bus and polkit**, and the class checks it again (a person, `1000` to `59999`, never the user that runs it). `ReadWritePaths=` has the repository because the library keeps there the lock that says a restore is reading, so that a prune does not take what is being read. A restore that was killed while it was given leaves a shut folder under `<uid>/` that only root can take.
