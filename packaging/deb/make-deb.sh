#!/bin/sh
# Makes sysdeck's .deb, in $1 (default target/deb), on the Debian or Ubuntu it is run on: it
# builds with cargo, installs into a folder with the same Makefile the RPM uses, and packs that.
#
# The distribution's rustc is too old, so cargo comes from rustup (https://rustup.rs). What else
# the build needs:
#
#   sudo apt install build-essential clang libclang-dev pkg-config linux-libc-dev dpkg-dev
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
    -p sysdeck-repod -p sysdeck-groupd -p sysdeck-ufwd -p sysdeck-sysctld -p sysdeck-logindd -p sysdeck-netd -p sysdeck-selinuxd

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 0755 "$root"
make -C packaging install DESTDIR="$root" TARGET="${CARGO_TARGET_DIR:-$top/target}/release"
install -Dm0644 LICENSE "$root/usr/share/doc/sysdeck/copyright"

mkdir -p "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<EOF
Package: sysdeck
Version: $version-$release
Architecture: $arch
Maintainer: Álvaro Castillo <31448043+sincorchetes@users.noreply.github.com>
Section: admin
Priority: optional
Depends: libc6 (>= $libc), libgcc-s1, dbus, polkitd, systemd, udev
Recommends: packagekit, network-manager, udisks2
Suggests: usbguard, bolt, fwupd, podman | docker.io, ufw
Homepage: https://github.com/sincorchetes/sysdeck
Description: terminal dashboard to manage a Linux machine, and its system services
 Network, audio, power, services, journal, packages, firewall and more, without
 a command to remember. What needs a privilege is done by small system services,
 each with a user of its own, started on demand by D-Bus and asking polkit
 before they do anything.
EOF
install -m0755 packaging/deb/postinst packaging/deb/prerm packaging/deb/postrm "$root/DEBIAN/"
install -m0644 packaging/deb/triggers "$root/DEBIAN/"

mkdir -p "$out"
dpkg-deb --root-owner-group --build "$root" "$out/sysdeck_$version-${release}_$arch.deb"
