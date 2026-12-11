{ runCommand, writeShellScript, bashInteractive, systemd, dbus, foot, sysdeck-wm }:

# The entry of a login screen that starts `sysdeck-wm` on the bare screen.
let
  target = "sysdeck-wm-session.target";

  # The first program of the compositor, once its socket exists: tells the user's services where
  # it is, starts those of a graphical session and opens a terminal, so the screen is not empty.
  startup = writeShellScript "sysdeck-wm-startup" ''
    ${dbus}/bin/dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE
    ${systemd}/bin/systemctl --user start ${target}
    exec ${foot}/bin/foot
  '';

  # A login shell, so the session has the environment of a login on a console.
  session = writeShellScript "sysdeck-wm-session" ''
    exec ${bashInteractive}/bin/bash --login -c '
      # With any of these it would try to be a window of a session that is not there.
      unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
      export XDG_CURRENT_DESKTOP=sysdeck XDG_SESSION_TYPE=wayland
      ${systemd}/bin/systemd-cat -t sysdeck-wm ${sysdeck-wm}/bin/sysdeck-wm ${startup}
      ${systemd}/bin/systemctl --user stop ${target}
      ${systemd}/bin/systemctl --user unset-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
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
      'After=graphical-session-pre.target' > $out/lib/systemd/user/${target}
  ''
