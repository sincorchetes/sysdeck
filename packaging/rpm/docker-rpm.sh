#!/bin/sh
# Makes sysdeck's RPMs with Docker, from any distribution, as docker-deb.sh makes the .debs: runs
# make-sources.sh on this machine (it needs git and cargo, and the network for the crates), then
# rpmbuild inside the image given as $1 (default fedora:latest), and leaves the packages in $2
# (default target/rpm).
#
#   packaging/rpm/docker-rpm.sh                       # Fedora
#   packaging/rpm/docker-rpm.sh almalinux:10          # AlmaLinux 10, with EPEL for libseat
#
# The rustc of the distributions is older than the one the crates ask for, so cargo comes from
# rustup in the container and rpmbuild is not asked to check the BuildRequires that are packages
# of Rust (`--nodeps`); the others are installed by hand below. The volumes with rustup and the
# build are kept, so the next run is quick; `docker volume rm` them to start over.
set -eu

top=$(cd "$(dirname "$0")/../.." && pwd)
base=${1:-fedora:latest}
out=${2:-$top/target/rpm}
name=sysdeck-rpm-$(printf '%s' "$base" | tr -c 'a-zA-Z0-9_.-' '-')
mkdir -p "$out"
out=$(cd "$out" && pwd)
sources=$(mktemp -d)
trap 'rm -rf "$sources"' EXIT

"$top/packaging/rpm/make-sources.sh" "$sources"

docker run --rm \
    -v "$top/packaging/rpm/sysdeck.spec:/sysdeck.spec:ro" \
    -v "$sources:/sources:ro" \
    -v "$out:/out" \
    -v "$name-rustup:/opt/rust" \
    -e "OWNER=$(id -u):$(id -g)" \
    -e "BASE=$base" \
    "$base" sh -ec '
        case "$BASE" in
            almalinux:*|rockylinux:*) dnf install -y epel-release; dnf config-manager --set-enabled crb ;;
        esac
        dnf install -y rpm-build gcc make pkgconf-pkg-config clang clang-devel kernel-headers glibc-devel \
            systemd-rpm-macros pam-devel selinux-policy-devel libseat-devel libinput-devel bzip2 curl
        export RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=/opt/rust/cargo PATH=/opt/rust/cargo/bin:$PATH
        [ -x /opt/rust/cargo/bin/cargo ] || curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs \
            | sh -s -- -y --profile minimal --default-toolchain stable
        mkdir -p /root/rpmbuild/SOURCES
        cp /sources/*.tar.gz /root/rpmbuild/SOURCES/
        rpmbuild -bb --nodeps /sysdeck.spec
        cp /root/rpmbuild/RPMS/*/*.rpm /out/
        chown "$OWNER" /out/*.rpm'

echo "made in $out"
