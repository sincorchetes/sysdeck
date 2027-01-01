#!/bin/sh
# Builds the packages of sysdeck for one distribution, installs them in a machine of that
# distribution that is thrown away afterwards, and runs the checks of packaging/vmtest/checks in it:
# each one in a machine of its own, with the profiles of AppArmor in enforce (Debian) or SELinux
# enforcing (AlmaLinux), as the package leaves them. See README.md.
#
#   packaging/vmtest/run.sh debian|almalinux [--packages DIR] [CHECK...]
#
# With no CHECK, every check of the distribution. `--packages DIR` uses packages that are already
# built (what an earlier run left in target/vmtest/packages-DISTRO). It needs docker and /dev/kvm.
# It ends with 0 if every check passed.
set -eu

top=$(cd "$(dirname "$0")/../.." && pwd)
here=$top/packaging/vmtest
work=${SYSDECK_VMTEST_DIR:-$top/target/vmtest}

distro=${1:-}
case "$distro" in
debian) image=debian.qcow2 checks="services backups-mount zfs polkit libvirt login" ;;
almalinux) image=almalinux.qcow2 checks="services selinuxd zfs polkit libvirt login" ;;
*)
    echo "usage: $0 debian|almalinux [--packages DIR] [CHECK...]" >&2
    exit 64
    ;;
esac
shift
packages=
if [ "${1:-}" = --packages ]; then
    packages=$(cd "$2" && pwd)
    shift 2
fi
[ $# -gt 0 ] && checks=$*

[ -e /dev/kvm ] || {
    echo "there is no /dev/kvm: the machines need it" >&2
    exit 69
}
[ -f "$work/images/$image" ] || {
    echo "there is no $work/images/$image: run packaging/vmtest/fetch-images.sh" >&2
    exit 66
}
mkdir -p "$work/out"

docker build -q -t sysdeck-vmtest "$here" >/dev/null

if [ -z "$packages" ]; then
    packages=$work/packages-$distro
    rm -rf "$packages"
    mkdir -p "$packages"
    if [ "$distro" = debian ]; then
        "$top/packaging/deb/docker-deb.sh" debian:trixie "$packages"
    else
        # The two tarballs are made from what is committed: commit first.
        "$top/packaging/rpm/make-sources.sh" "$work/rpm-sources"
        docker run --rm -e "OWNER=$(id -u):$(id -g)" \
            -v "$work/rpm-sources:/sources:ro" \
            -v "$top/packaging/rpm:/spec:ro" \
            -v "$here:/vmtest:ro" \
            -v "$packages:/out" \
            -v sysdeck-vmtest-rpm:/root/rpmbuild \
            almalinux:10 sh /vmtest/build-rpm.sh
    fi
fi

failed=
for check in $checks; do
    name=$distro-$check
    echo "== $name"
    status=0
    docker run --rm -m 8g --device /dev/kvm \
        -v "$work/images:/images:ro" \
        -v "$packages:/packages:ro" \
        -v "$here/checks:/checks:ro" \
        -v "$here:/vmtest:ro" \
        -v "$work/out:/out" \
        sysdeck-vmtest sh /vmtest/boot.sh "$name" "$image" "$check.sh" || status=$?
    log=$work/out/$name.log
    grep -E '^(PASS|FAIL|SKIP):|^== summary' "$log" || :
    # A check passes if it ended well, said so itself, and no line of it is a failure.
    if [ "$status" != 0 ] || ! grep -q '^== summary: 0 failed' "$log" || grep -q '^FAIL:' "$log"; then
        failed="$failed $name"
    fi
done

if [ -n "$failed" ]; then
    echo "failed:$failed (the logs are in $work/out)"
    exit 1
fi
echo "every check of $distro passed (the logs are in $work/out)"
