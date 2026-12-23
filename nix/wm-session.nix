{ lib, runCommand, writeShellScript, bashInteractive, systemd, dbus, sysdeck-wm
, sysdeck, lockMinutes
# Whether the session starts the clipboard history (`clipboard-module.nix` installs its unit).
, clipboard }:

# The entry of a login screen that starts `sysdeck-wm` on the bare screen.
let
  target = "sysdeck-wm-session.target";
  # `sysdeck-sessiond`, which locks by asking logind, which the compositor listens to.
  sessiond = "sysdeck-wm-sessiond.service";

  # The first program of the compositor, once its socket exists: tells the user's services where
  # it is, starts those of a graphical session and opens a terminal, so the screen is not empty.
  startup = writeShellScript "sysdeck-wm-startup" ''
    ${dbus}/bin/dbus-update-activation-environment --systemd WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_SESSION_ID
    ${systemd}/bin/systemctl --user start ${target}
    exec sysdeck-window --terminal
  '';

  # A login shell, so the session has the environment of a login on a console.
  session = writeShellScript "sysdeck-wm-session" ''
    exec ${bashInteractive}/bin/bash --login -c '
      # With any of these it would try to be a window of a session that is not there.
      unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
      export XDG_CURRENT_DESKTOP=sysdeck XDG_SESSION_TYPE=wayland
      ${systemd}/bin/systemd-cat -t sysdeck-wm ${sysdeck-wm}/bin/sysdeck-wm ${startup}
      ${systemd}/bin/systemctl --user stop ${target}
      ${systemd}/bin/systemctl --user unset-environment WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_ID
    '
  '';
in
runCommand "sysdeck-wm-session"
{
  passthru.providedSessions = [ "sysdeck-wm" ];
}
  ''
    mkdir -p $out/share/wayland-sessions $out/lib/systemd/user
    printf '%s\n' '[Desktop Entry]' 'Name=sysdeck window manager' 'Type=Application' \
      'Exec=${session}' 'DesktopNames=sysdeck' > $out/share/wayland-sessions/sysdeck-wm.desktop
    printf '%s\n' '[Unit]' 'Description=Session of sysdeck-wm' \
      'BindsTo=graphical-session.target' 'Wants=graphical-session-pre.target' \
      'After=graphical-session-pre.target' 'Wants=${sessiond}' \
      ${lib.optionalString clipboard "'Wants=sysdeck-clipboardd.service'"} \
      > $out/lib/systemd/user/${target}
    # The unit is the template of `packaging/user/`, with the folder of the programs filled in.
    sed 's|@BINDIR@|${sysdeck}/bin|g' ${../packaging/user/sysdeck-wm-sessiond.service.in} \
      > $out/lib/systemd/user/${sessiond}
    ${lib.optionalString (lockMinutes != null) ''
      mkdir -p $out/lib/systemd/user/${sessiond}.d
      printf '%s\n' '[Service]' 'Environment=SYSDECK_SESSIOND_LOCK_MINUTES=${toString lockMinutes}' \
        > $out/lib/systemd/user/${sessiond}.d/lock-minutes.conf
    ''}
  ''
