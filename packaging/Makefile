# Installs sysdeck: the dashboard, its services and what the services need (D-Bus, systemd, udev,
# polkit, users). The RPM runs this too, so what is tested by hand is what the package installs.
#
#   cargo build --release --locked -p sysdeck -p sysdeckd -p sysdeck-signalsd \
#       -p sysdeck-priorityd -p sysdeck-powerd -p sysdeck-fand -p sysdeck-gpud \
#       -p sysdeck-repod -p sysdeck-groupd -p sysdeck-ufwd -p sysdeck-zfsd -p sysdeck-sysctld -p sysdeck-logindd -p sysdeck-netd -p sysdeck-selinuxd -p sysdeck-backupd -p sysdeck-backup-cycle -p sysdeck-backup-lvm -p sysdeck-backup-zfs-run -p sysdeck-backup-btrfs-run -p sysdeck-backup-guest-run -p sysdeck-backup-capture -p sysdeck-backup-custody -p sysdeck-backup-schedule -p sysdeck-grant
#   sudo make -C packaging install
#   sudo make -C packaging activate
#
# No service is given a file of the system by this: root gives the files of one service with
# `sysdeck-grant enable NAME` (see GRANTS below and README.md).
#
# `make uninstall` takes it all away again. `DESTDIR=/some/folder` installs into a folder, to look.

PREFIX      ?= /usr
BINDIR      ?= $(PREFIX)/bin
LIBEXECDIR  ?= $(PREFIX)/libexec/sysdeck
DATADIR     ?= $(PREFIX)/share
UNITDIR     ?= $(PREFIX)/lib/systemd/system
SYSUSERSDIR ?= $(PREFIX)/lib/sysusers.d
TMPFILESDIR ?= $(PREFIX)/lib/tmpfiles.d
MODULESLOADDIR ?= $(PREFIX)/lib/modules-load.d
UDEVDIR     ?= $(PREFIX)/lib/udev/rules.d
# Where `cargo build --release` left the programs.
TARGET      ?= ../target/release
DESTDIR     ?=

# The services, as unit:bus name:user. The unit is also the program, and the user has the group
# of its own name (see sysusers.conf).
SERVICES = \
	sysdeckd:org.sysdeck.Daemon1:sysdeckd \
	sysdeck-signalsd:org.sysdeck.Signals1:sysdeck-signals \
	sysdeck-priorityd:org.sysdeck.Priority1:sysdeck-priority \
	sysdeck-powerd:org.sysdeck.Power1:sysdeck-power \
	sysdeck-fand:org.sysdeck.Fans1:sysdeck-fan \
	sysdeck-gpud:org.sysdeck.Gpu1:sysdeck-gpu \
	sysdeck-repod:org.sysdeck.Repositories1:sysdeck-repo \
	sysdeck-groupd:org.sysdeck.Groups1:sysdeck-group \
	sysdeck-ufwd:org.sysdeck.Ufw1:sysdeck-ufw \
	sysdeck-zfsd:org.sysdeck.Zfs1:sysdeck-zfs \
	sysdeck-sysctld:org.sysdeck.Sysctl1:sysdeck-sysctl \
	sysdeck-logindd:org.sysdeck.Logind1:sysdeck-logind \
	sysdeck-netd:org.sysdeck.Network1:sysdeck-net \
	sysdeck-selinuxd:org.sysdeck.Selinux1:sysdeck-selinux \
	sysdeck-backupd:org.sysdeck.Backups1:sysdeck-backupd

PERMISSIONS = power saving charge fan gpu

# The services that write files of the system, each with its file of tmpfiles rules in `grants/`.
# They are installed where systemd-tmpfiles does not read, so nothing is given at install: root
# gives the files of one service with `sysdeck-grant enable NAME`, which copies its rules to
# /etc/tmpfiles.d, and takes them away with `sysdeck-grant disable NAME`.
GRANTS = groupd repod netd selinuxd sysctld logindd powerd fand gpud
GRANTSDIR ?= $(DATADIR)/sysdeck/grants

# The classes of request of ZFS, each served by a program of its own (see docs/design/volumes.md).
ZFS_CLASSES = read dataset pool create destroy key

# The two classes of the system backups that hold CAP_SYS_ADMIN (see docs/design/backups.md).
BACKUP_CLASSES = snapshot mount capture restore zfs-snapshot zfs-mount btrfs-snapshot btrfs-mount
# The folders of the programs the classes run (lvs, lvcreate, blkid, mount, btrfs, zfs...), as a
# list like PATH: absolute, no empty part, no repeats. Each program is taken from the first folder
# that has it, and the same list is the PATH of the program. A system that has not merged /usr
# keeps them in two folders (Debian: btrfs and mount in /usr/bin, lvm in /usr/sbin).
TOOLDIR     ?= /usr/sbin:/usr/bin

# The folder of the repository of the backups, which the unit that copies may write, and the
# option of the driver of a run that makes it copy: empty, a run is a trial and copies nothing.
# For a real copy: make install CAPTURE='--capture /run/sysdeck-backup-capture.sock'
REPOSITORY ?= /var/lib/sysdeck-backup-repository
CAPTURE    ?=
# What the unit that freezes guests is told about libvirt: nothing, so that it reads the
# configuration of libvirt for itself (see sysdeck-backup-guest-run@.service.in).
LIBVIRT    ?=

SUBST = sed -e 's|@LIBEXECDIR@|$(LIBEXECDIR)|g' -e 's|@TOOLDIR@|$(TOOLDIR)|g' -e 's|@REPOSITORY@|$(REPOSITORY)|g' -e 's|@CAPTURE@|$(CAPTURE)|g' -e 's|@LIBVIRT@|$(LIBVIRT)|g'

.PHONY: install install-grants install-window install-login install-apparmor uninstall activate

# The login manager, as the package sysdeck-login installs it; it changes nothing about how the
# machine logs in. `login/install.sh` is the way to try it from the repository.
LOGINDIR    ?= $(PREFIX)/libexec/sysdeck-login
SYSCONFDIR  ?= /etc
PAM_FAMILY  ?= rhel
# The kiosk (built in its own workspace, `crates/sysdeck-kiosk`, into the same TARGET) and the window that
# draws with the processor, which is the one it shows (docs/design/kiosk.md).
LOGIN_PROGRAMS = sysdeck-entryd sysdeck-entry-worker sysdeck-session-exec sysdeck-keyring-login sysdeck-greeter sysdeck-window \
	sysdeck-kiosk sysdeck-softwindow
LOGIN_SUBST = sed -e 's|@LIBEXEC@|$(LOGINDIR)|g'

install-login:
	install -Dm0644 login/README.md $(DESTDIR)$(DATADIR)/doc/sysdeck-login/README.md
	for p in $(LOGIN_PROGRAMS); do \
		install -Dm0755 $(TARGET)/$$p $(DESTDIR)$(LOGINDIR)/$$p; \
	done
	$(LOGIN_SUBST) login/greeter-compositor | install -Dm0755 /dev/stdin $(DESTDIR)$(LOGINDIR)/greeter-compositor
	for u in sysdeck-entryd sysdeck-greeter; do \
		$(LOGIN_SUBST) login/units/$$u.service | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/$$u.service; \
	done
	install -Dm0644 login/sysusers.conf $(DESTDIR)$(SYSUSERSDIR)/sysdeck-login.conf
	install -Dm0644 login/pam/sysdeck-entry.$(PAM_FAMILY) $(DESTDIR)$(SYSCONFDIR)/pam.d/sysdeck-entry
	install -Dm0644 login/pam/sysdeck-greeter $(DESTDIR)$(SYSCONFDIR)/pam.d/sysdeck-greeter
	# The security policy of the family: SELinux modules, an AppArmor profile, or none.
	if [ "$(PAM_FAMILY)" = debian ]; then $(LOGIN_SUBST) login/apparmor/sysdeck-entryd \
		| install -Dm0644 /dev/stdin $(DESTDIR)$(SYSCONFDIR)/apparmor.d/sysdeck-entryd; fi

# The profiles of AppArmor of the services, for the family that uses it (Debian, Ubuntu): `make install
# install-apparmor`. The folder of the programs goes into each, as it does for the login manager.
APPARMOR_SERVICES = groupd sysctld logindd repod netd powerd fand gpud daemon signalsd priorityd selinuxd ufwd ufw-run \
	backupd backup-cycle backup-schedule backup-guest-run backup-maintain backup-capture backup-restorer backup-run backup-run-btrfs backup-run-zfs \
	zfsd zfs-run
APPARMORDIR ?= $(SYSCONFDIR)/apparmor.d
install-apparmor:
	install -Dm0644 apparmor/abstractions/sysdeck-service $(DESTDIR)$(APPARMORDIR)/abstractions/sysdeck-service
	for s in $(APPARMOR_SERVICES); do \
		sed -e 's|@LIBEXEC@|$(LIBEXECDIR)|g' apparmor/sysdeck-$$s \
			| install -Dm0644 /dev/stdin $(DESTDIR)$(APPARMORDIR)/sysdeck-$$s; \
	done

# The window and its menu entries, apart: a server has no use for them. Build it first with
# `cargo build --release --locked -p sysdeck-window`.
install-window:
	install -Dm0755 $(TARGET)/sysdeck-window $(DESTDIR)$(BINDIR)/sysdeck-window
	for d in ../data/desktop/*.desktop; do \
		install -Dm0644 $$d $(DESTDIR)$(DATADIR)/applications/$${d##*/}; \
	done

# The grants and the tool that gives them, which `install` brings (a target of its own, so that
# `nix/tests/grants.nix` installs them as a package does). Not in a folder of tmpfiles: nothing
# reads them until root says so.
install-grants:
	install -Dm0755 $(TARGET)/sysdeck-grant $(DESTDIR)$(BINDIR)/sysdeck-grant
	for g in $(GRANTS); do \
		install -Dm0644 grants/$$g.conf $(DESTDIR)$(GRANTSDIR)/$$g.conf; \
	done

install: install-grants
	install -Dm0755 $(TARGET)/sysdeck $(DESTDIR)$(BINDIR)/sysdeck
	for s in $(SERVICES); do \
		unit=$${s%%:*}; rest=$${s#*:}; bus=$${rest%%:*}; user=$${rest#*:}; \
		install -Dm0755 $(TARGET)/$$unit $(DESTDIR)$(LIBEXECDIR)/$$unit; \
		$(SUBST) systemd/$$unit.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/$$unit.service; \
		sed -e "s|@BUS@|$$bus|g" -e "s|@USER@|$$user|g" dbus/bus.conf.in \
			| install -Dm0644 /dev/stdin $(DESTDIR)$(DATADIR)/dbus-1/system.d/$$bus.conf; \
		$(SUBST) -e "s|@BUS@|$$bus|g" -e "s|@USER@|$$user|g" -e "s|@UNIT@|$$unit|g" dbus/bus.service.in \
			| install -Dm0644 /dev/stdin $(DESTDIR)$(DATADIR)/dbus-1/system-services/$$bus.service; \
	done
	for p in $(PERMISSIONS); do \
		install -Dm0755 libexec/sysdeck-$$p-permissions $(DESTDIR)$(LIBEXECDIR)/sysdeck-$$p-permissions; \
	done
	# The program that runs ufw, started by its socket.
	install -Dm0755 $(TARGET)/sysdeck-ufw-run $(DESTDIR)$(LIBEXECDIR)/sysdeck-ufw-run
	install -Dm0644 systemd/sysdeck-ufw-run.socket $(DESTDIR)$(UNITDIR)/sysdeck-ufw-run.socket
	$(SUBST) systemd/sysdeck-ufw-run@.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-ufw-run@.service
	# The program that runs ZFS, once for each class of request, started by its own socket.
	install -Dm0755 $(TARGET)/sysdeck-zfs-run $(DESTDIR)$(LIBEXECDIR)/sysdeck-zfs-run
	for c in $(ZFS_CLASSES); do \
		install -Dm0644 systemd/sysdeck-zfs-run-$$c.socket $(DESTDIR)$(UNITDIR)/sysdeck-zfs-run-$$c.socket; \
		$(SUBST) systemd/sysdeck-zfs-run-$$c@.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-zfs-run-$$c@.service; \
	done
	# The system backups: the program of each of the two classes, started by its own socket, and
	# the program of a run, started by the socket in front of it.
	install -Dm0755 $(TARGET)/sysdeck-backup-run $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-run
	install -Dm0755 $(TARGET)/sysdeck-backup-run-zfs $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-run-zfs
	install -Dm0755 $(TARGET)/sysdeck-backup-run-btrfs $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-run-btrfs
	install -Dm0755 $(TARGET)/sysdeck-backup-cycle $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-cycle
	install -Dm0755 $(TARGET)/sysdeck-backup-capture $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-capture
	install -Dm0755 $(TARGET)/sysdeck-backup-restorer $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-restorer
	install -Dm0755 $(TARGET)/sysdeck-backup-custody $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-custody
	install -Dm0755 $(TARGET)/sysdeck-backup-maintain $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-maintain
	install -Dm0755 $(TARGET)/sysdeck-backup-schedule $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-schedule
	$(SUBST) systemd/sysdeck-backup-scheduled.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-backup-scheduled.service
	install -Dm0644 systemd/sysdeck-backup-scheduled.timer systemd/sysdeck-backup-maintain.timer -t $(DESTDIR)$(UNITDIR)
	$(SUBST) systemd/sysdeck-backup-maintain.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-backup-maintain.service
	for c in $(BACKUP_CLASSES); do \
		install -Dm0644 systemd/sysdeck-backup-run-$$c.socket $(DESTDIR)$(UNITDIR)/sysdeck-backup-run-$$c.socket; \
		$(SUBST) systemd/sysdeck-backup-run-$$c@.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-backup-run-$$c@.service; \
	done
	install -Dm0644 systemd/sysdeck-backup-cycle.socket $(DESTDIR)$(UNITDIR)/sysdeck-backup-cycle.socket
	$(SUBST) systemd/sysdeck-backup-cycle@.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-backup-cycle@.service
	# The unit that freezes the libvirt guests around a snapshot, started by the socket of its own.
	install -Dm0755 $(TARGET)/sysdeck-backup-guest-run $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-guest-run
	install -Dm0644 systemd/sysdeck-backup-guest-run.socket $(DESTDIR)$(UNITDIR)/sysdeck-backup-guest-run.socket
	$(SUBST) systemd/sysdeck-backup-guest-run@.service.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UNITDIR)/sysdeck-backup-guest-run@.service
	$(SUBST) udev.rules.in | install -Dm0644 /dev/stdin $(DESTDIR)$(UDEVDIR)/70-sysdeck.rules
	install -Dm0644 sysusers.conf $(DESTDIR)$(SYSUSERSDIR)/sysdeck.conf
	install -Dm0644 tmpfiles.conf $(DESTDIR)$(TMPFILESDIR)/sysdeck.conf
	install -Dm0644 modules-load.conf $(DESTDIR)$(MODULESLOADDIR)/sysdeck-backup.conf
	install -Dm0644 ../data/polkit/org.sysdeck.policy $(DESTDIR)$(DATADIR)/polkit-1/actions/org.sysdeck.policy
	install -Dm0644 polkit-rules.js $(DESTDIR)$(DATADIR)/polkit-1/rules.d/60-sysdeck.rules
	# Not where polkit reads it: whoever freezes guests fills it in and copies it (see the file).
	install -Dm0644 polkit-backup-guest.rules.example $(DESTDIR)$(DATADIR)/doc/sysdeck/polkit-backup-guest.rules.example
	# The font of the icons, with its license beside it, as the OFL asks.
	install -Dm0644 ../data/fonts/sysdeck-icons.ttf $(DESTDIR)$(DATADIR)/fonts/sysdeck-icons/sysdeck-icons.ttf
	install -Dm0644 ../data/fonts/OFL.txt $(DESTDIR)$(DATADIR)/fonts/sysdeck-icons/OFL.txt

uninstall:
	# The grants are taken away first, while the tool and its rules are still there: each file goes
	# back as it was written down, and what a package before this one gave at install, which has no
	# record, goes back to root's group and loses the group's right to write.
	if [ -z "$(DESTDIR)" ] && [ -x $(BINDIR)/sysdeck-grant ]; then for g in $(GRANTS); do \
		$(BINDIR)/sysdeck-grant --grants $(GRANTSDIR) disable $$g || true; done; \
		rm -f /var/lib/sysdeck/grants/lock; rmdir /var/lib/sysdeck/grants /var/lib/sysdeck 2>/dev/null || true; fi
	rm -f $(DESTDIR)$(BINDIR)/sysdeck-grant
	rm -rf $(DESTDIR)$(GRANTSDIR)
	rm -f $(DESTDIR)$(BINDIR)/sysdeck $(DESTDIR)$(BINDIR)/sysdeck-window
	rm -f $(DESTDIR)$(DATADIR)/applications/sysdeck.desktop $(DESTDIR)$(DATADIR)/applications/sysdeck-terminal.desktop
	rm -rf $(DESTDIR)$(LIBEXECDIR)
	rm -rf $(DESTDIR)$(DATADIR)/fonts/sysdeck-icons
	rm -f $(DESTDIR)$(APPARMORDIR)/abstractions/sysdeck-service $(addprefix $(DESTDIR)$(APPARMORDIR)/sysdeck-,$(APPARMOR_SERVICES))
	for s in $(SERVICES); do \
		unit=$${s%%:*}; rest=$${s#*:}; bus=$${rest%%:*}; \
		rm -f $(DESTDIR)$(UNITDIR)/$$unit.service \
			$(DESTDIR)$(DATADIR)/dbus-1/system.d/$$bus.conf \
			$(DESTDIR)$(DATADIR)/dbus-1/system-services/$$bus.service; \
	done
	rm -f $(DESTDIR)$(UNITDIR)/sysdeck-ufw-run.socket $(DESTDIR)$(UNITDIR)/sysdeck-ufw-run@.service
	for c in $(ZFS_CLASSES); do rm -f $(DESTDIR)$(UNITDIR)/sysdeck-zfs-run-$$c.socket $(DESTDIR)$(UNITDIR)/sysdeck-zfs-run-$$c@.service; done
	for c in $(BACKUP_CLASSES); do rm -f $(DESTDIR)$(UNITDIR)/sysdeck-backup-run-$$c.socket $(DESTDIR)$(UNITDIR)/sysdeck-backup-run-$$c@.service; done
	rm -f $(DESTDIR)$(UNITDIR)/sysdeck-backup-guest-run.socket $(DESTDIR)$(UNITDIR)/sysdeck-backup-guest-run@.service $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-guest-run
	rm -f $(DESTDIR)$(UNITDIR)/sysdeck-backup-cycle.socket $(DESTDIR)$(UNITDIR)/sysdeck-backup-cycle@.service $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-run $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-run-zfs $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-run-btrfs $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-cycle $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-capture $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-restorer $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-custody $(DESTDIR)$(LIBEXECDIR)/sysdeck-backup-maintain $(DESTDIR)$(UNITDIR)/sysdeck-backup-maintain.service
	rm -f $(DESTDIR)$(UNITDIR)/sysdeck-backup-maintain.timer $(DESTDIR)$(UNITDIR)/sysdeck-backup-scheduled.service $(DESTDIR)$(UNITDIR)/sysdeck-backup-scheduled.timer
	rm -f $(DESTDIR)$(DATADIR)/polkit-1/rules.d/60-sysdeck.rules
	rm -f $(DESTDIR)$(DATADIR)/doc/sysdeck/polkit-backup-guest.rules.example
	# What sysdeck set in the kernel does not outlive it.
	if [ -z "$(DESTDIR)" ]; then rm -f /etc/sysctl.d/90-sysdeck.conf /etc/systemd/logind.conf.d/90-sysdeck.conf; fi
	rm -f $(DESTDIR)$(TMPFILESDIR)/sysdeck.conf $(DESTDIR)$(MODULESLOADDIR)/sysdeck-backup.conf
	rm -f $(DESTDIR)$(UDEVDIR)/70-sysdeck.rules $(DESTDIR)$(SYSUSERSDIR)/sysdeck.conf \
		$(DESTDIR)$(DATADIR)/polkit-1/actions/org.sysdeck.policy

# What has to be told to the machine once the files are there: the users, the udev rules (also
# for the devices that are already there), systemd and the bus. The services are not started: D-Bus
# starts each one when the dashboard first calls it. Users are left; `userdel` them if they go.
activate:
	systemd-sysusers $(SYSUSERSDIR)/sysdeck.conf
	systemd-tmpfiles --create $(TMPFILESDIR)/sysdeck.conf
	udevadm control --reload
	udevadm trigger --subsystem-match=cpu --subsystem-match=platform-profile \
		--subsystem-match=usb --subsystem-match=scsi_host --subsystem-match=power_supply \
		--subsystem-match=hwmon
	systemctl daemon-reload
	systemctl reload dbus.service
