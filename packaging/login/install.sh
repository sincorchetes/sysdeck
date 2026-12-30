#!/usr/bin/env bash
# Installs the login manager of sysdeck to try it, on AlmaLinux/RHEL/Fedora, Debian/Ubuntu and
# Arch. EXPERIMENTAL: try it on a virtual machine first. See README.md beside this file.
#
# Run it with `sudo bash install.sh COMMAND`:
#
#   install.sh install     copies programs, user, PAM files, units and security policy
#   install.sh enable      makes it the display manager from the next boot
#   install.sh disable     puts the previous display manager back
#   install.sh uninstall   disables it and removes everything it installed
#   install.sh logs        what happened in this boot, to send back
#
# `install` changes nothing about how the machine logs in: that is `enable`.
set -euo pipefail

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
target=${TARGET:-$here/../../target/release}
libexec=/usr/local/libexec/sysdeck-login
units=/etc/systemd/system
state=/var/lib/sysdeck-login
apparmor_profile=/etc/apparmor.d/sysdeck-entryd
# Written by earlier versions of this script; the launcher of the compositor does it now.
old_dropin=$units/sysdeck-greeter.service.d/10-virtio-gpu.conf
kiosk_dropin=$units/sysdeck-greeter.service.d/20-kiosk.conf
programs=(sysdeck-entryd sysdeck-entry-worker sysdeck-session-exec sysdeck-greeter sysdeck-window)
# The kiosk (docs/design/kiosk.md) in place of cage, if asked for: `COMPOSITOR=kiosk bash install.sh install`. It is
# built in its own workspace (`crates/sysdeck-kiosk`), and the window it shows is the one that draws with the processor.
compositor=${COMPOSITOR:-cage}
kiosk_target=${KIOSK_TARGET:-$here/../../crates/sysdeck-kiosk/target/release}
choice=/etc/sysdeck/greeter-compositor

die() { echo "install.sh: $*" >&2; exit 1; }
say() { echo "== $*"; }

family() {
  # shellcheck disable=SC1091
  . /etc/os-release
  case " ${ID:-} ${ID_LIKE:-} " in
    *" rhel "* | *" fedora "* | *" almalinux "*) echo rhel ;;
    *" debian "* | *" ubuntu "*) echo debian ;;
    *" arch "*) echo arch ;;
    *) die "this distribution is not one it is made for: ${PRETTY_NAME:-unknown}" ;;
  esac
}

selinux_active() {
  command -v selinuxenabled >/dev/null && selinuxenabled
}

apparmor_active() {
  command -v apparmor_parser >/dev/null && [ -d /sys/kernel/security/apparmor ]
}

check() {
  case "$compositor" in
    cage) [ -x /usr/bin/cage ] || die "cage is not installed (on AlmaLinux it is in EPEL)" ;;
    kiosk)
      [ -x "$kiosk_target/sysdeck-kiosk" ] || die "$kiosk_target/sysdeck-kiosk is not built (cargo build --release in crates/sysdeck-kiosk)"
      [ -x "$target/sysdeck-softwindow" ] || die "$target/sysdeck-softwindow is not built (cargo build --release -p sysdeck-softwindow)"
      ;;
    *) die "COMPOSITOR is cage or kiosk" ;;
  esac
  local program
  for program in "${programs[@]}"; do
    # The window of the GPU is cage's: the kiosk shows the one that draws with the processor.
    [ "$compositor" = kiosk ] && [ "$program" = sysdeck-window ] && continue
    [ -x "$target/$program" ] || die "$target/$program is not built (see README.md)"
  done
  if selinux_active; then
    command -v semodule >/dev/null || die "semodule is needed: install policycoreutils"
    command -v make >/dev/null && [ -f /usr/share/selinux/devel/Makefile ] ||
      die "make and selinux-policy-devel are needed to build the SELinux module"
  fi
}

label_selinux() {
  # The policy of the login manager: a module that gives the supervisor and the worker a domain each
  # (`docs/design/mac-policies.md`), built here against the policy of the machine. It also names the
  # files, so there is nothing to label by hand.
  local build
  build=$(mktemp -d)
  # The second module is the kiosk's two domains (the kiosk, which has the card and the keys, and the window,
  # which has none); it needs the first, and is loaded with it whether or not the kiosk is the compositor.
  cp "$here"/selinux/sysdeck_login.{te,fc,if} "$here"/selinux/sysdeck_kiosk.{te,fc,if} "$build"/
  make -C "$build" -f /usr/share/selinux/devel/Makefile sysdeck_login.pp sysdeck_kiosk.pp >/dev/null ||
    { rm -rf "$build"; die "the SELinux modules did not build"; }
  # The two modules of earlier versions, which only patched the domain of display managers.
  semodule -r sysdeck_login_files 2>/dev/null || true
  semodule -i "$build/sysdeck_login.pp" -i "$build/sysdeck_kiosk.pp" || { rm -rf "$build"; die "the SELinux modules did not load"; }
  rm -rf "$build"
  # The login screen runs in the domain of the module (see the file for why it is a drop-in).
  install -Dm0644 "$here/selinux/greeter-context.conf" "$units/sysdeck-greeter.service.d/10-selinux.conf"
  restorecon -RF "$libexec" "$units/sysdeck-greeter.service"
}

# Copies $1 to $2 with mode $3, writing in where the programs are.
place() {
  sed "s|@LIBEXEC@|$libexec|g" "$1" | install -m"$3" /dev/stdin "$2"
}

remove_old_dropin() {
  rm -f "$old_dropin"
  rmdir "$(dirname "$old_dropin")" 2>/dev/null || true
}

do_install() {
  local distro program
  distro=$(family)
  check
  say "programs into $libexec"
  install -d -m0755 "$libexec" "$state"
  for program in "${programs[@]}"; do
    [ "$compositor" = kiosk ] && [ "$program" = sysdeck-window ] && continue
    install -m0755 "$target/$program" "$libexec/$program"
  done
  place "$here/greeter-compositor" "$libexec/greeter-compositor" 0755
  if [ "$compositor" = kiosk ]; then
    say "the kiosk, and the window that draws with the processor"
    install -m0755 "$kiosk_target/sysdeck-kiosk" "$libexec/sysdeck-kiosk"
    install -m0755 "$target/sysdeck-softwindow" "$libexec/sysdeck-softwindow"
    install -Dm0644 /dev/stdin "$choice" <<<"kiosk"
    install -d -m0755 "$(dirname "$kiosk_dropin")"
    place "$here/units/sysdeck-greeter-kiosk.conf" "$kiosk_dropin" 0644
  else
    rm -f "$choice" "$kiosk_dropin"
  fi
  say "user of the login screen"
  install -Dm0644 "$here/sysusers.conf" /etc/sysusers.d/sysdeck-login.conf
  systemd-sysusers /etc/sysusers.d/sysdeck-login.conf
  say "PAM services ($distro)"
  install -m0644 "$here/pam/sysdeck-entry.$distro" /etc/pam.d/sysdeck-entry
  install -m0644 "$here/pam/sysdeck-greeter" /etc/pam.d/sysdeck-greeter
  say "units"
  local unit
  for unit in sysdeck-entryd.service sysdeck-greeter.service; do
    place "$here/units/$unit" "$units/$unit" 0644
  done
  remove_old_dropin
  if selinux_active; then
    say "SELinux: the module of the login manager (a domain for the supervisor and one for the worker)"
    label_selinux
  fi
  # After the labels, which systemd reads when it loads a unit.
  systemctl daemon-reload
  if apparmor_active; then
    say "AppArmor: profile loaded (enforce)"
    place "$here/apparmor/sysdeck-entryd" "$apparmor_profile" 0644
    apparmor_parser -r "$apparmor_profile"
  fi
  say "installed. Nothing has changed about how this machine logs in: run 'install.sh enable'."
}

# The unit file the display manager of the machine is, if there is one.
current_manager() {
  local link=$units/display-manager.service
  [ -L "$link" ] && readlink -f "$link" || true
}

do_enable() {
  [ -x "$libexec/sysdeck-entryd" ] || die "run 'install.sh install' first"
  local previous
  previous=$(current_manager)
  if [ -n "$previous" ] && [ "${previous##*/}" != sysdeck-entryd.service ]; then
    say "in place of $previous (kept installed; 'install.sh disable' puts it back)"
    install -d -m0755 "$state"
    echo "$previous" >"$state/previous-display-manager"
  fi
  systemctl enable --force sysdeck-entryd.service
  if [ "$(systemctl get-default)" != graphical.target ]; then
    say "the default target is not graphical: 'systemctl set-default graphical.target'"
  fi
  say "from the next boot. Way out: Ctrl+Alt+F3, or add systemd.unit=multi-user.target to the"
  say "kernel line of the boot loader."
}

do_disable() {
  systemctl disable sysdeck-entryd.service 2>/dev/null || true
  if [ -s "$state/previous-display-manager" ]; then
    local previous
    previous=$(cat "$state/previous-display-manager")
    # By hand: on Debian the units of display managers cannot be enabled.
    ln -sfn "$previous" "$units/display-manager.service"
    systemctl daemon-reload
    say "$previous is the display manager again from the next boot"
  fi
}

do_uninstall() {
  do_disable
  if [ -f "$apparmor_profile" ]; then
    apparmor_parser -R "$apparmor_profile" 2>/dev/null || true
    rm -f "$apparmor_profile"
  fi
  rm -f "$kiosk_dropin"
  rm -f "$units/sysdeck-entryd.service" "$units/sysdeck-greeter.service" "$units/sysdeck-greeter.service.d/10-selinux.conf"
  rmdir "$units/sysdeck-greeter.service.d" 2>/dev/null || true
  remove_old_dropin
  rm -f /etc/pam.d/sysdeck-entry /etc/pam.d/sysdeck-greeter /etc/sysusers.d/sysdeck-login.conf
  rm -rf "$libexec" "$state" /var/lib/sysdeck-greeter /run/sysdeck
  rm -f "$choice"
  userdel sysdeck-greeter 2>/dev/null || true
  # Last: a module cannot go while a file or a rule still names its type.
  if selinux_active; then
    # The kiosk's first: it needs the types of the other.
    semodule -r sysdeck_kiosk 2>/dev/null || true
    semodule -r sysdeck_login 2>/dev/null || true
  fi
  systemctl daemon-reload
  say "uninstalled"
}

do_logs() {
  journalctl -b --no-pager -u sysdeck-entryd.service -u sysdeck-greeter.service
  journalctl -b --no-pager -t sysdeck-entryd -t sysdeck-entry-worker
  # PAM moves the login screen to a scope of its own, so -u does not see what it says.
  local greeter
  if greeter=$(id -u sysdeck-greeter 2>/dev/null); then
    echo "--- the login screen"
    journalctl -b --no-pager "_UID=$greeter"
    ps -o pid,tty,stat,args -u "$greeter" || echo "no processes"
  fi
  echo "--- graphics"
  ls -l /dev/dri || true
  systemd-detect-virt || true
  if selinux_active && command -v ausearch >/dev/null; then
    echo "--- SELinux denials"
    ausearch -m AVC,USER_AVC,SELINUX_ERR -ts boot 2>/dev/null || echo "none"
  fi
  if apparmor_active; then
    echo "--- AppArmor"
    journalctl -b --no-pager -k --grep 'apparmor.*sysdeck' || echo "none"
  fi
}

[ "$(id -u)" = 0 ] || die "run it as root"
case "${1:-}" in
  install) do_install ;;
  enable) do_enable ;;
  disable) do_disable ;;
  uninstall) do_uninstall ;;
  logs) do_logs ;;
  *) die "use: install.sh install|enable|disable|uninstall|logs" ;;
esac
