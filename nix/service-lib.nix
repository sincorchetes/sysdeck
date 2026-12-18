{ pkgs }:

# What the system services of sysdeck share: the D-Bus files of one service and its sandbox.
rec {
  # D-Bus policy and activation file of one service, installed under the paths that
  # `services.dbus.packages` reads (share/dbus-1/{system.d,system-services}).
  dbusFilesOf = { name, bus, serviceUser, exec, unit }: pkgs.symlinkJoin {
    name = "${name}-dbus";
    paths = [
      (pkgs.writeTextDir "share/dbus-1/system.d/${bus}.conf" ''
        <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
         "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
        <busconfig>
          <policy user="root">
            <allow own="${bus}"/>
          </policy>
          <policy user="${serviceUser}">
            <allow own="${bus}"/>
          </policy>
          <!-- Any local user may call the service. Who may do what is polkit's to decide:
               every method asks it first. -->
          <policy context="default">
            <allow send_destination="${bus}"/>
          </policy>
        </busconfig>
      '')
      (pkgs.writeTextDir "share/dbus-1/system-services/${bus}.service" ''
        [D-BUS Service]
        Name=${bus}
        Exec=${exec}
        User=${serviceUser}
        SystemdService=${unit}.service
      '')
    ];
  };
  
  # What every service of sysdeck gets: no new privileges, a read-only system, no devices.
  # The capabilities and the address families are each service's own.
  sandbox = {
    NoNewPrivileges = true;
    ProtectSystem = "strict";
    ProtectHome = true;
    PrivateTmp = true;
    PrivateDevices = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectControlGroups = true;
    RestrictNamespaces = true;
    RestrictRealtime = true;
    LockPersonality = true;
    MemoryDenyWriteExecute = true;
    SystemCallArchitectures = "native";
  };
}
