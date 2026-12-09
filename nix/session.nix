{ lib, runCommand, niri, mako, swaylock, polkit_gnome, sysdeck }:

# The "sysdeck desktop" session that a login screen offers: niri with sysdeck's configuration.
runCommand "sysdeck-session"
{
  passthru.providedSessions = [ "sysdeck" ];
}
  ''
    install -Dm0644 ${../data/session/niri.kdl} $out/share/sysdeck/niri.kdl
    substituteInPlace $out/share/sysdeck/niri.kdl \
      --replace-fail @notifications@ ${lib.getExe mako} \
      --replace-fail @locker@ ${lib.getExe swaylock} \
      --replace-fail @polkitAgent@ ${polkit_gnome}/libexec/polkit-gnome-authentication-agent-1

    install -Dm0755 ${../data/session/sysdeck-session} $out/bin/sysdeck-session
    substituteInPlace $out/bin/sysdeck-session \
      --replace-fail @config@ $out/share/sysdeck/niri.kdl

    install -Dm0644 ${../data/session/sysdeck.desktop} $out/share/wayland-sessions/sysdeck.desktop
    substituteInPlace $out/share/wayland-sessions/sysdeck.desktop \
      --replace-fail @session@ $out/bin/sysdeck-session

    for unit in sysdeck-sessiond sysdeck-lock; do
      install -Dm0644 ${../data/session}/$unit.service $out/lib/systemd/user/$unit.service
    done
    substituteInPlace $out/lib/systemd/user/sysdeck-sessiond.service \
      --replace-fail @sessiond@ ${sysdeck}/bin/sysdeck-sessiond
    substituteInPlace $out/lib/systemd/user/sysdeck-lock.service \
      --replace-fail @locker@ ${lib.getExe swaylock}

    # A configuration niri would refuse stops the build, not the login.
    ${lib.getExe niri} validate --config $out/share/sysdeck/niri.kdl
  ''
