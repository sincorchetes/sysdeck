#!/bin/sh
# Makes sysdeck's Arch packages with Docker, from any distribution, and leaves them in $1 (default
# target/arch). makepkg does not run as root, so it runs as a user made for it in the container.
#
# The first run needs the network (packages, crates). The volumes with the crates and the build
# are kept, so the next one is quick; `docker volume rm` them to start over.
set -eu

top=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-$top/target/arch}
mkdir -p "$out"
out=$(cd "$out" && pwd)

docker run --rm \
    -v "$top:/src:ro" \
    -v "$out:/out" \
    -v sysdeck-arch-build:/build \
    -v sysdeck-arch-registry:/cargo/registry \
    -e "OWNER=$(id -u):$(id -g)" \
    archlinux:base-devel sh -ec '
        pacman -Syu --noconfirm --needed rust clang pkgconf make linux-api-headers pam seatd libinput
        useradd -m builder
        mkdir -p /build/work /build/pkg
        chown -R builder /build /cargo
        cd /src/packaging/arch
        runuser -u builder -- env CARGO_HOME=/cargo BUILDDIR=/build/work PKGDEST=/build/pkg \
            SRCDEST=/build/work makepkg --force --nodeps
        cp /build/pkg/*.pkg.tar.zst /out/
        chown "$OWNER" /out/*.pkg.tar.zst'

echo "made in $out"
