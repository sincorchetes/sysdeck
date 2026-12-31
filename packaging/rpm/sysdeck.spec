# sysdeck: the terminal dashboard and the services that let it change what needs a privilege.
#
# Built offline (as mock and koji build): the crates come in a second tarball made by
# `packaging/rpm/make-sources.sh`, which also makes the first.

# Rust leaves no debug information that rpm could split off, and asking for it fails the build.
%global debug_package %{nil}

Name:           sysdeck
Version:        0.1.0
Release:        27%{?dist}
Summary:        Terminal dashboard to manage a Linux machine, and its system services
# The license of the program. The crates built into it are MIT, Apache-2.0, ISC and the like; the
# list of them is in the vendored tarball.
License:        GPL-3.0-or-later
URL:            https://github.com/sincorchetes/sysdeck
Source0:        %{name}-%{version}.tar.gz
Source1:        %{name}-%{version}-vendor.tar.gz

BuildRequires:  cargo >= 1.85
BuildRequires:  rust >= 1.85
BuildRequires:  gcc
BuildRequires:  make
BuildRequires:  pkgconf-pkg-config
# rustables (nftables over netlink) makes its bindings with bindgen while it builds.
BuildRequires:  clang
BuildRequires:  clang-devel
BuildRequires:  kernel-headers
BuildRequires:  glibc-devel
BuildRequires:  systemd-rpm-macros
# The login manager links PAM.
BuildRequires:  pam-devel
# The kiosk of the login screen links libseat (the seat) and libinput (the keys).
BuildRequires:  pkgconfig(libseat)
BuildRequires:  pkgconfig(libinput)
# The window that the kiosk shows (sysdeck-softwindow) links xkbcommon (the keymap).
BuildRequires:  pkgconfig(xkbcommon)
# The policy of SELinux of the services, which is compiled here (packaging/selinux).
BuildRequires:  selinux-policy-devel

# Where the policy goes: `targeted`, the one of RHEL and Fedora.
%global selinuxtype targeted
%global selinuxmodule sysdeck
%global selinuxmodule_backups sysdeck_backups
%global selinuxmodule_login sysdeck_login
# The domains of the kiosk and of the window it shows; it needs the types of the one above.
%global selinuxmodule_kiosk sysdeck_kiosk
# The services that have a domain of their own (packaging/selinux).
%global sysdeck_domain_services sysdeck-groupd.service sysdeck-sysctld.service sysdeck-logindd.service sysdeck-repod.service sysdeck-netd.service sysdeck-powerd.service sysdeck-fand.service sysdeck-gpud.service sysdeckd.service sysdeck-signalsd.service sysdeck-priorityd.service sysdeck-selinuxd.service sysdeck-ufwd.service sysdeck-zfsd.service sysdeck-backupd.service

Requires:       dbus
# Where there is a policy of SELinux, its rules for the services come with the package: without
# them the services run in the domain of systemd and not in one of their own.
Requires:       (%{name}-selinux = %{version}-%{release} if selinux-policy-%{selinuxtype})
Requires:       polkit
Requires:       systemd
Requires(post): systemd
Requires(post): systemd-udev
%{?systemd_requires}

%description
sysdeck is a dashboard for the terminal: network, audio, power, services, journal, updates,
firewall and more, without a command to remember. What needs a privilege is done by small system
services, each with a user of its own and only the capability it needs, started on demand by D-Bus
and asking polkit before they do anything.

%package selinux
Summary:        The SELinux policy of the system services of sysdeck
BuildArch:      noarch
Requires:       %{name} = %{version}-%{release}
Requires:       selinux-policy-%{selinuxtype}
Requires(post): selinux-policy-%{selinuxtype}
%{?selinux_requires}

%description selinux
A domain of its own for each system service of sysdeck (sysdeck_groupd_t, sysdeck_sysctld_t and so
on), so that each can write only the files that its unit opens for writing. Installed with sysdeck
where the machine has the policy 'targeted'.

%package window
Summary:        sysdeck in a window of its own, with its menu entries
Requires:       %{name}%{?_isa} = %{version}-%{release}
# Loaded when it runs, so rpm cannot find them by itself.
Requires:       libwayland-client
Requires:       libxkbcommon
Requires:       vulkan-loader
Recommends:     mesa-vulkan-drivers
Recommends:     libX11
Recommends:     libXcursor
Recommends:     libXi
Recommends:     libxkbcommon-x11

%description window
Shows sysdeck in a window drawn with the GPU, so no other terminal is needed. Apart from the
rest so that a server does not carry graphics libraries.

%package login
Summary:        The login manager of sysdeck (experimental)
# chvt, to bring the screen to the front.
Requires:       kbd
Requires:       pam
Requires:       systemd
# Loaded when the screen is drawn, so rpm cannot find them by itself. The kiosk and the window that
# draws with the processor need no GPU stack.
Requires:       libwayland-client
Requires:       libxkbcommon
Requires:       dejavu-sans-mono-fonts
Requires(post): policycoreutils
Requires(post): selinux-policy-base

%description login
A login screen in place of GDM: a supervisor, a worker that talks to PAM and an unprivileged
screen. Experimental. Installing it changes nothing about how the machine logs in: enable it with
'systemctl enable --force sysdeck-entryd.service', and go back with
'systemctl enable --force gdm.service'.

%prep
%autosetup -n %{name}-%{version} -a 1
# The crates are in vendor-crates/, so cargo needs no network. (vendor/ is rustables, patched by us.)
mkdir -p .cargo
cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor-crates"
EOF

%build
cargo build --release --offline --locked -j%{_smp_build_ncpus} \
    -p sysdeck -p sysdeckd -p sysdeck-signalsd -p sysdeck-priorityd \
    -p sysdeck-powerd -p sysdeck-fand -p sysdeck-gpud -p sysdeck-repod -p sysdeck-groupd -p sysdeck-ufwd -p sysdeck-zfsd -p sysdeck-sysctld -p sysdeck-logindd -p sysdeck-netd -p sysdeck-selinuxd -p sysdeck-window \
    -p sysdeck-entryd -p sysdeck-entry-worker -p sysdeck-session-exec -p sysdeck-greeter \
    -p sysdeck-backupd -p sysdeck-backup-cycle -p sysdeck-backup-lvm -p sysdeck-backup-zfs-run -p sysdeck-backup-btrfs-run \
    -p sysdeck-backup-guest-run -p sysdeck-backup-capture -p sysdeck-backup-custody -p sysdeck-backup-schedule \
    -p sysdeck-grant -p sysdeck-softwindow
# The compositor of the login screen is a workspace of its own; it goes into the same folder.
cargo build --release --offline --locked -j%{_smp_build_ncpus} \
    --manifest-path crates/sysdeck-kiosk/Cargo.toml --target-dir target

# The policy of SELinux of the services, from its three files.
make -C packaging/selinux -f %{_datadir}/selinux/devel/Makefile %{selinuxmodule}.pp %{selinuxmodule_backups}.pp
make -C packaging/login/selinux -f %{_datadir}/selinux/devel/Makefile %{selinuxmodule_login}.pp %{selinuxmodule_kiosk}.pp
bzip2 -9 -f packaging/login/selinux/%{selinuxmodule_login}.pp packaging/login/selinux/%{selinuxmodule_kiosk}.pp
bzip2 -9 -f packaging/selinux/%{selinuxmodule}.pp packaging/selinux/%{selinuxmodule_backups}.pp

%install
install -D -m 0644 packaging/selinux/%{selinuxmodule}.pp.bz2 \
    %{buildroot}%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule}.pp.bz2
install -D -m 0644 packaging/selinux/%{selinuxmodule_backups}.pp.bz2 \
    %{buildroot}%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_backups}.pp.bz2
install -D -m 0644 packaging/login/selinux/%{selinuxmodule_login}.pp.bz2 \
    %{buildroot}%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_login}.pp.bz2
install -D -m 0644 packaging/login/selinux/%{selinuxmodule_kiosk}.pp.bz2 \
    %{buildroot}%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_kiosk}.pp.bz2
install -D -m 0644 packaging/login/selinux/greeter-context.conf \
    %{buildroot}%{_unitdir}/sysdeck-greeter.service.d/10-selinux.conf
%make_install -C packaging install-window install-login \
    LOGINDIR=%{_libexecdir}/sysdeck-login SYSCONFDIR=%{_sysconfdir} \
    PREFIX=%{_prefix} BINDIR=%{_bindir} LIBEXECDIR=%{_libexecdir}/%{name} \
    DATADIR=%{_datadir} UNITDIR=%{_unitdir} SYSUSERSDIR=%{_sysusersdir} TMPFILESDIR=%{_tmpfilesdir} MODULESLOADDIR=%{_modulesloaddir} \
    UDEVDIR=%{_udevrulesdir} TARGET=%{_builddir}/%{name}-%{version}/target/release

%post
# The users, which nothing in the package owns files of, so now is soon enough.
systemd-sysusers %{_sysusersdir}/%{name}.conf >/dev/null 2>&1 || :
# The runtime folders and the lock files. No service is given a file of the system here: root
# gives the files of one service with `sysdeck-grant enable NAME` (%{_datadir}/sysdeck/grants).
systemd-tmpfiles --create %{_tmpfilesdir}/%{name}.conf >/dev/null 2>&1 || :
# The udev rules, also for the devices that are already there.
%udev_rules_update
udevadm trigger --subsystem-match=cpu --subsystem-match=platform-profile \
    --subsystem-match=usb --subsystem-match=scsi_host --subsystem-match=power_supply \
    --subsystem-match=hwmon >/dev/null 2>&1 || :
# The bus reads the new policy and activation files.
systemctl reload dbus.service >/dev/null 2>&1 || :

# A package that brings or replaces a repository file or /etc/group gives it the group again, if
# root gave that grant: its rules are in /etc/tmpfiles.d then, and nowhere before.
%transfiletriggerin -- /etc/yum.repos.d /etc/group
for g in repod groupd; do
    [ -f %{_sysconfdir}/tmpfiles.d/%{name}-$g.conf ] && \
        systemd-tmpfiles --create %{_sysconfdir}/tmpfiles.d/%{name}-$g.conf >/dev/null 2>&1 || :
done

%preun
# Removed for good: the grants that root gave are taken away while the tool is still there. Each
# file goes back as it was written down; what a package before this one gave at install, which has
# no record, goes back to root's group and loses the group's right to write.
if [ $1 -eq 0 ]; then
    for g in groupd repod netd selinuxd sysctld logindd powerd fand gpud; do
        %{_bindir}/sysdeck-grant disable $g >/dev/null 2>&1 || :
    done
fi

%pre selinux
%selinux_relabel_pre -s %{selinuxtype}

%post selinux
%selinux_modules_install -s %{selinuxtype} %{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule}.pp.bz2 %{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_backups}.pp.bz2
%selinux_relabel_post -s %{selinuxtype}
# A service that was running keeps the domain it started in until it is started again: the ones that
# have a domain of their own now are restarted (they start again on the next call, by D-Bus).
systemctl try-restart %{sysdeck_domain_services} >/dev/null 2>&1 || :

%preun selinux
# Before the module goes: a process that is in a domain that no longer exists cannot be signalled by
# systemd, and the bus refuses to talk to it, so the service would stay broken until a reboot.
if [ $1 -eq 0 ]; then
    systemctl stop %{sysdeck_domain_services} >/dev/null 2>&1 || :
fi

%postun selinux
if [ $1 -eq 0 ]; then
    %selinux_modules_uninstall -s %{selinuxtype} %{selinuxmodule} %{selinuxmodule_backups}
    # What had a type of the module has none now (`unlabeled_t`), and systemd could not run the
    # programs: they get the ones of the rest of the policy again.
    restorecon -RF %{_libexecdir}/%{name} %{_sysconfdir}/sysctl.d/90-sysdeck.conf \
        %{_sysconfdir}/systemd/logind.conf.d %{_sysconfdir}/netplan %{_sharedstatedir}/sysdeck-group \
        %{_sharedstatedir}/sysdeck-repo %{_sharedstatedir}/sysdeck-net /run/sysdeck-fan \
        %{_sysconfdir}/sysdeck %{_sharedstatedir}/sysdeck-backup %{_sharedstatedir}/sysdeck-backup-maintain \
        %{_sharedstatedir}/sysdeck-backup-restore %{_sharedstatedir}/sysdeck-backup-guest \
        %{_sharedstatedir}/sysdeck-backup-repository /run/sysdeck-backup /run/sysdeck-backup-guest \
        /run/sysdeck-backup-mnt \
        >/dev/null 2>&1 || :
    %selinux_relabel_post -s %{selinuxtype}
fi

%postun
# Removed for good: what sysdeck set does not outlive it. The files of the system were put back by
# `sysdeck-grant disable` before the tool went (%%preun); a record that could not be put back is
# left where it is.
if [ $1 -eq 0 ]; then
    rm -f /etc/sysctl.d/90-sysdeck.conf
    rm -f /etc/systemd/logind.conf.d/90-sysdeck.conf
    rm -f %{_sharedstatedir}/sysdeck/grants/lock
    rmdir %{_sharedstatedir}/sysdeck/grants %{_sharedstatedir}/sysdeck >/dev/null 2>&1 || :
fi
%udev_rules_update
# A service that is running is started again, with the new program. None is enabled: D-Bus starts
# each on its first call.
%systemd_postun_with_restart sysdeckd.service sysdeck-signalsd.service sysdeck-priorityd.service sysdeck-powerd.service sysdeck-fand.service sysdeck-gpud.service sysdeck-repod.service sysdeck-groupd.service sysdeck-ufwd.service sysdeck-zfsd.service sysdeck-sysctld.service sysdeck-logindd.service sysdeck-netd.service sysdeck-selinuxd.service sysdeck-backupd.service

%post login
systemd-sysusers %{_sysusersdir}/sysdeck-login.conf >/dev/null 2>&1 || :
if selinuxenabled 2>/dev/null; then
    # The domains of the login manager, and its labels (the old two modules go first). A failure is shown.
    semodule -r sysdeck_login_files >/dev/null 2>&1 || :
    semodule -i %{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_login}.pp.bz2 \
        -i %{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_kiosk}.pp.bz2 || :
    restorecon -RF %{_libexecdir}/sysdeck-login %{_unitdir}/sysdeck-greeter.service || :
fi

%preun login
# Removed for good: no longer the display manager. Not stopped: a session may be open.
if [ $1 -eq 0 ]; then
    systemctl disable sysdeck-entryd.service >/dev/null 2>&1 || :
fi

%postun login
if [ $1 -eq 0 ] && selinuxenabled 2>/dev/null; then
    # The kiosk's first: it needs the types of the other.
    semodule -r sysdeck_kiosk || :
    semodule -r sysdeck_login || :
    # What had a type of the module has none now, and systemd could not run the programs.
    restorecon -RF %{_libexecdir}/sysdeck-login %{_unitdir}/sysdeck-greeter.service /run/sysdeck >/dev/null 2>&1 || :
fi

%files
%license LICENSE THIRD-PARTY
%{_bindir}/sysdeck
# The tool that gives a service the files of the system it writes, and the rules of each grant,
# in a folder that systemd-tmpfiles does not read.
%{_bindir}/sysdeck-grant
%{_datadir}/sysdeck/
%{_libexecdir}/%{name}/
%{_unitdir}/sysdeck*.service
# Those of the login manager, which the glob above takes too.
%exclude %{_unitdir}/sysdeck-entryd.service
%exclude %{_unitdir}/sysdeck-greeter.service
%{_unitdir}/sysdeck-ufw-run.socket
%{_unitdir}/sysdeck-zfs-run-*.socket
# The sockets and timers of the system backups.
%{_unitdir}/sysdeck-backup-*.socket
%{_unitdir}/sysdeck-backup-*.timer
%{_sysusersdir}/%{name}.conf
%{_tmpfilesdir}/%{name}.conf
%{_modulesloaddir}/%{name}-backup.conf
%{_udevrulesdir}/70-%{name}.rules
%{_datadir}/dbus-1/system.d/org.sysdeck.*.conf
%{_datadir}/dbus-1/system-services/org.sysdeck.*.service
%{_datadir}/polkit-1/actions/org.sysdeck.policy
%{_datadir}/polkit-1/rules.d/60-sysdeck.rules
%doc %{_datadir}/doc/sysdeck/polkit-backup-guest.rules.example
%{_datadir}/fonts/sysdeck-icons

%files selinux
%license LICENSE THIRD-PARTY
%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule}.pp.*
%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_backups}.pp.*
%ghost %verify(not md5 size mode mtime) %{_sharedstatedir}/selinux/%{selinuxtype}/active/modules/200/%{selinuxmodule}
%ghost %verify(not md5 size mode mtime) %{_sharedstatedir}/selinux/%{selinuxtype}/active/modules/200/%{selinuxmodule_backups}

%files window
%license LICENSE THIRD-PARTY
%{_bindir}/sysdeck-window
%{_datadir}/applications/sysdeck.desktop
%{_datadir}/applications/sysdeck-terminal.desktop

%files login
%license LICENSE THIRD-PARTY
%doc %{_datadir}/doc/sysdeck-login/README.md
%{_libexecdir}/sysdeck-login/
%{_unitdir}/sysdeck-entryd.service
%{_unitdir}/sysdeck-greeter.service
%{_unitdir}/sysdeck-greeter.service.d/
%{_sysusersdir}/sysdeck-login.conf
%config(noreplace) %{_sysconfdir}/pam.d/sysdeck-entry
%config(noreplace) %{_sysconfdir}/pam.d/sysdeck-greeter
%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_login}.pp.*
%{_datadir}/selinux/packages/%{selinuxtype}/%{selinuxmodule_kiosk}.pp.*

%changelog
* Thu Dec 31 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-27
- The login screen is the kiosk alone: sysdeck-login no longer requires cage, Vulkan or Mesa,
  and no longer carries the window that drew with the GPU inside cage.

* Thu Dec 31 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-26
- sysdeck-login carries the kiosk, the window that draws with the processor and the SELinux
  module of the two.

* Thu Dec 10 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-25
- sysdeck-login requires kbd.

* Thu Dec 10 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-24
- The login manager, in the package sysdeck-login.

* Thu Dec 10 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-23
- The window and its menu entries, in the package sysdeck-window.

* Mon Dec 07 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-22
- The service that creates, deletes and updates groups (sysdeck-groupd).

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-21
- A package file can be installed from Files (i).

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-20
- An unsigned package file is confirmed with y and Enter.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-19
- An rpm with no signature is offered to be installed after typing yes, as other unsigned files.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-18
- With pacman, a package file is installed from the terminal with its command written.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-17
- A package file can be installed from Packages (f); an unsigned one only after typing yes.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-16
- A command handed to the terminal is typed once the shell has finished starting.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-15
- With pacman, e among the repositories writes the command that edits them in the terminal.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-14
- With pacman, optimized builds are installed by the user: their command is written in the terminal.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-13
- With pacman, only the whole system is updated and nothing is installed while updates are pending.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-12
- Updates can be downloaded now and installed at the next restart (d), and canceled (x).

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-11
- Space switches an apt repository on or off.
- The package lists are refreshed with r, and after changing the repositories.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-10
- Packages can be narrowed to one repository.
- With apt, repositories are listed, edited and deleted.
- sysdeck-repod can remove its own repositories again after tmpfiles has run.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-9
- A package that the backend sends more than once is listed once.

* Fri Dec 04 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-8
- Updates are listed at once; what each is about is read when it is opened.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-7
- Several packages can be marked, across searches, and installed or removed together.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-6
- sysdeck-repod starts again: its unit no longer hides /etc.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-5
- Editing a repository shows its section as it is.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-4
- Repositories that are there can be edited.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-3
- A changed repository is shown at once; boxes wear the colors of the profile.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-2
- The service that adds package repositories.

* Thu Dec 03 2026 Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com> - 0.1.0-1
- First package: the dashboard and its six services.
