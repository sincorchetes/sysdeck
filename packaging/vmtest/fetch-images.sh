#!/bin/sh
# Fetches the cloud images that packaging/vmtest boots, Debian 13 and AlmaLinux 10, and checks each
# against the list of checksums that its distribution publishes next to it. They are kept in
# target/vmtest/images and never changed: each machine runs on an overlay.
#
#   packaging/vmtest/fetch-images.sh [debian] [almalinux]
#
# The list of checksums comes from the same server as the image, over TLS: it shows that the image
# arrived whole, and it is as trustworthy as that server. Neither list's signature is checked here.
set -eu

top=$(cd "$(dirname "$0")/../.." && pwd)
images=${SYSDECK_VMTEST_DIR:-$top/target/vmtest}/images
mkdir -p "$images"

# fetch NAME FOLDER FILE LIST TOOL: FILE of FOLDER, checked with TOOL against LIST of FOLDER.
fetch() {
    name=$1 folder=$2 file=$3 list=$4 tool=$5
    work=$(mktemp -d "$images/.fetch.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    echo "fetching $folder/$file"
    curl -fL --proto '=https' -o "$work/$file" "$folder/$file"
    curl -fsSL --proto '=https' -o "$work/list" "$folder/$list"
    # The line of the list that names this file, and only that one.
    grep -E "[ *]$file\$" "$work/list" >"$work/sum" || {
        echo "$list does not name $file" >&2
        exit 1
    }
    (cd "$work" && "$tool" -c sum)
    mv "$work/$file" "$images/$name.qcow2"
    rm -rf "$work"
    trap - EXIT
    echo "kept as $images/$name.qcow2"
}

[ $# -gt 0 ] || set -- debian almalinux
for distro in "$@"; do
    case "$distro" in
    debian)
        # Not the image named genericcloud: its kernel has neither the driver of a virtio GPU nor uinput,
        # which the check of the login screen needs.
        fetch debian https://cloud.debian.org/images/cloud/trixie/latest \
            debian-13-generic-amd64.qcow2 SHA512SUMS sha512sum
        ;;
    almalinux)
        fetch almalinux https://repo.almalinux.org/almalinux/10/cloud/x86_64/images \
            AlmaLinux-10-GenericCloud-latest.x86_64.qcow2 CHECKSUM sha256sum
        ;;
    *)
        echo "usage: $0 [debian] [almalinux]" >&2
        exit 64
        ;;
    esac
done
