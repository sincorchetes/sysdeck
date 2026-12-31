#!/bin/sh
# Makes sysdeck's .debs (sysdeck, sysdeck-window and sysdeck-login) in $1 (default target/deb),
# on the Debian or Ubuntu it is run on: it builds with cargo, installs into folders with the same
# Makefile the RPM uses, and packs them.
#
# The distribution's rustc is too old, so cargo comes from rustup (https://rustup.rs). What else
# the build needs:
#
#   sudo apt install build-essential clang libclang-dev libpam0g-dev pkg-config linux-libc-dev dpkg-dev \
#       libseat-dev libinput-dev
set -eu

top=$(cd "$(dirname "$0")/../.." && pwd)
cd "$top"
out=${1:-$top/target/deb}

need=1.96
have=$(rustc --version | sed -n 's/^rustc \([0-9]*\.[0-9]*\).*/\1/p')
if [ "$(printf '%s\n%s\n' "$need" "${have:-0}" | sort -V | head -n 1)" != "$need" ]; then
    echo "rustc $need or newer is needed, this is ${have:-none}: install it with rustup" >&2
    exit 1
fi

# The version of the programs and the release the RPM spec counts, so both say the same.
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
release=$(sed -n 's/^Release: *\([0-9]*\).*/\1/p' packaging/rpm/sysdeck.spec)
arch=$(dpkg --print-architecture)
# The binaries need the C library they were built against, or a newer one.
libc=$(dpkg-query -W -f '${Version}' libc6 | sed 's/-.*//')

cargo build --release --locked -p sysdeck -p sysdeckd -p sysdeck-signalsd \
    -p sysdeck-priorityd -p sysdeck-powerd -p sysdeck-fand -p sysdeck-gpud \
    -p sysdeck-repod -p sysdeck-groupd -p sysdeck-ufwd -p sysdeck-zfsd -p sysdeck-sysctld -p sysdeck-logindd \
    -p sysdeck-netd -p sysdeck-selinuxd -p sysdeck-window -p sysdeck-entryd \
    -p sysdeck-entry-worker -p sysdeck-session-exec -p sysdeck-greeter \
    -p sysdeck-backupd -p sysdeck-backup-cycle -p sysdeck-backup-lvm -p sysdeck-backup-zfs-run -p sysdeck-backup-btrfs-run \
    -p sysdeck-backup-guest-run -p sysdeck-backup-capture -p sysdeck-backup-custody -p sysdeck-backup-schedule \
    -p sysdeck-grant -p sysdeck-softwindow
# The compositor of the login screen is a workspace of its own; it goes into the same folder.
cargo build --release --locked --manifest-path crates/sysdeck-kiosk/Cargo.toml \
    --target-dir "${CARGO_TARGET_DIR:-$top/target}"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# Installs into the folder of package $1 with the targets and variables given after it.
stage() {
    root=$work/$1
    shift
    mkdir -p "$root/DEBIAN"
    chmod 0755 "$root"
    make -C packaging "$@" DESTDIR="$root" TARGET="${CARGO_TARGET_DIR:-$top/target}/release"
    install -Dm0644 LICENSE "$root/usr/share/doc/${root##*/}/copyright"
    # The notices of the crates built into it, which the licenses of most of them ask to travel with it.
    install -Dm0644 THIRD-PARTY "$root/usr/share/doc/${root##*/}/THIRD-PARTY"
}

# Packs the folder of package $1; its fields of dependencies and description come on stdin.
pack() {
    {
        printf 'Package: %s\nVersion: %s-%s\nArchitecture: %s\n' "$1" "$version" "$release" "$arch"
        printf 'Maintainer: Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com>\n'
        printf 'Section: admin\nPriority: optional\n'
        printf 'Homepage: https://github.com/sincorchetes/sysdeck\n'
        cat
    } >"$work/$1/DEBIAN/control"
    dpkg-deb --root-owner-group --build "$work/$1" "$out/$1_$version-${release}_$arch.deb"
}

stage sysdeck install install-apparmor
install -m0755 packaging/deb/postinst packaging/deb/prerm packaging/deb/postrm "$work/sysdeck/DEBIAN/"
install -m0644 packaging/deb/triggers "$work/sysdeck/DEBIAN/"
pack sysdeck <<EOF
Depends: libc6 (>= $libc), libgcc-s1, dbus, polkitd, systemd, udev
Recommends: packagekit, network-manager, udisks2, apparmor
Suggests: usbguard, bolt, fwupd, podman | docker.io, ufw
Description: terminal dashboard to manage a Linux machine, and its system services
 Network, audio, power, services, journal, packages, firewall and more, without
 a command to remember. What needs a privilege is done by small system services,
 each with a user of its own, started on demand by D-Bus and asking polkit
 before they do anything.
EOF

stage sysdeck-window install-window
pack sysdeck-window <<EOF
Depends: sysdeck (= $version-$release), libc6 (>= $libc), libgcc-s1, libwayland-client0, libxkbcommon0, libvulkan1
Recommends: mesa-vulkan-drivers, libx11-6, libxcursor1, libxi6, libxkbcommon-x11-0
Description: sysdeck in a window of its own, with its menu entries
 Shows sysdeck in a window drawn with the GPU, so no other terminal is needed.
EOF

stage sysdeck-login install-login PAM_FAMILY=debian LOGINDIR=/usr/libexec/sysdeck-login
for script in postinst prerm postrm; do
    install -m0755 "packaging/deb/login.$script" "$work/sysdeck-login/DEBIAN/$script"
done
printf '/etc/%s\n' pam.d/sysdeck-entry pam.d/sysdeck-greeter apparmor.d/sysdeck-entryd \
    >"$work/sysdeck-login/DEBIAN/conffiles"
pack sysdeck-login <<EOF
Depends: libc6 (>= $libc), libgcc-s1, libpam0g, libpam-modules, libpam-runtime, libpam-systemd, systemd, cage, kbd, libseat1, libinput10, libwayland-client0, libxkbcommon0, libvulkan1, mesa-vulkan-drivers, fonts-dejavu-core
Recommends: libpam-gnome-keyring, apparmor
Description: the login manager of sysdeck (experimental)
 A login screen in place of GDM: a supervisor, a worker that talks to PAM and an
 unprivileged screen. Installing it changes nothing about how the machine logs
 in; /usr/share/doc/sysdeck-login/README.md says how to enable it.
EOF
