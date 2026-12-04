#!/bin/sh
# Makes sysdeck's .deb with Docker, from any distribution: runs make-deb.sh inside the Debian or
# Ubuntu image given as $1 (default debian:bookworm) and leaves the package in $2 (default
# target/deb). The package runs on that release and newer ones, so build on the oldest you target.
#
#   packaging/deb/docker-deb.sh                  # Debian 12 and newer
#   packaging/deb/docker-deb.sh ubuntu:24.04     # Ubuntu 24.04 and newer
#
# The first run needs the network (packages, rustup, crates). The image and the volumes with the
# crates and the build are kept, so the next one is quick; `docker volume rm` them to start over.
set -eu

top=$(cd "$(dirname "$0")/../.." && pwd)
base=${1:-debian:bookworm}
out=${2:-$top/target/deb}
name=sysdeck-deb-$(printf '%s' "$base" | tr -c 'a-zA-Z0-9_.-' '-')
mkdir -p "$out"
out=$(cd "$out" && pwd)

# No build context: the sources are mounted when it runs, not copied into the image.
docker build -t "$name" --build-arg "BASE=$base" - <"$top/packaging/deb/Dockerfile"

# The sources are read-only; the package is handed back to whoever ran this.
docker run --rm \
    -v "$top:/src:ro" \
    -v "$out:/out" \
    -v "$name-target:/target" \
    -v "$name-registry:/opt/cargo/registry" \
    -e CARGO_TARGET_DIR=/target \
    -e "OWNER=$(id -u):$(id -g)" \
    "$name" sh -ec '/src/packaging/deb/make-deb.sh /out; chown "$OWNER" /out/*.deb'

echo "made in $out"
