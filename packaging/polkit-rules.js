// What sysdeck-netd asks of systemd and networkd to apply netplan's files, and nothing else.
// A change that nobody confirms is undone by the service itself, so it cannot be asked of the
// user at that moment.
polkit.addRule(function (action, subject) {
    if (subject.user != "sysdeck-net") {
        return;
    }
    if (action.id == "org.freedesktop.systemd1.reload-daemon" ||
        action.id == "org.freedesktop.network1.reload" ||
        action.id == "org.freedesktop.network1.reconfigure") {
        return polkit.Result.YES;
    }
    // Only the restart the service does (finding A-69 of the audit of 2026-12-29): not a stop,
    // a reload or any other verb on the unit.
    if (action.id == "org.freedesktop.systemd1.manage-units" &&
        action.lookup("unit") == "netplan-configure.service" &&
        action.lookup("verb") == "restart") {
        return polkit.Result.YES;
    }
});

// There is no rule here for the unit that freezes the libvirt guests of the system backups
// (sysdeck-backup-guest). Letting it connect to libvirt for writing is only as narrow as libvirt
// makes it, which is a setting of the machine and not of this package: where libvirt does not ask
// polkit about each call, that connection is the whole of libvirt. The rule is a file to fill in
// and copy by hand, with what must be true first: polkit-backup-guest.rules.example, installed
// with the documentation.
