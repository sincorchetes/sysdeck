#!/bin/sh
# Runs inside an almalinux:10 container, for run.sh: builds the RPMs of sysdeck from the two tarballs
# in /sources (packaging/rpm/make-sources.sh makes them) and the spec in /spec, and leaves them in
# /out for the user that OWNER names. /root/rpmbuild is a volume, so the next build is quicker.
set -eu
dnf -y install rpm-build dnf-plugins-core epel-release >/dev/null
dnf config-manager --set-enabled crb >/dev/null 2>&1 || true
mkdir -p /root/rpmbuild/SOURCES
cp /sources/* /root/rpmbuild/SOURCES/
dnf -y builddep /spec/sysdeck.spec >/dev/null
# The volume keeps what earlier builds made: only this build's packages are handed out.
rm -rf /root/rpmbuild/RPMS
rpmbuild -ba /spec/sysdeck.spec
cp /root/rpmbuild/RPMS/*/*.rpm /out/
chown "$OWNER" /out/*.rpm
