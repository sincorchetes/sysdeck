#!/bin/sh
# Makes the two tarballs that sysdeck.spec builds from, in $1 (default ~/rpmbuild/SOURCES):
#
#   sysdeck-VERSION.tar.gz         what is committed (git archive), under sysdeck-VERSION/
#   sysdeck-VERSION-vendor.tar.gz  the crates, under vendor-crates/, so the build needs no network
#
# It needs the network (cargo fetches the crates) and git; the build that follows needs neither.
# Run it from anywhere inside the repository, on a machine that has cargo.
set -eu

top=$(git rev-parse --show-toplevel)
cd "$top"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
out=${1:-$HOME/rpmbuild/SOURCES}
mkdir -p "$out"

git archive --format=tar.gz --prefix="sysdeck-$version/" -o "$out/sysdeck-$version.tar.gz" HEAD

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# `cargo vendor` leaves out the crates that are paths in the workspace (vendor/rustables). The kiosk
# of the login screen is a workspace of its own, with a lock file of its own: its crates go in too.
cargo vendor --locked --versioned-dirs --sync crates/sysdeck-kiosk/Cargo.toml \
    "$work/vendor-crates" >/dev/null
tar -C "$work" -czf "$out/sysdeck-$version-vendor.tar.gz" vendor-crates

echo "made in $out:"
ls -l "$out/sysdeck-$version.tar.gz" "$out/sysdeck-$version-vendor.tar.gz"
