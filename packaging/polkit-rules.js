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
    if (action.id == "org.freedesktop.systemd1.manage-units" &&
        action.lookup("unit") == "netplan-configure.service") {
        return polkit.Result.YES;
    }
});

// What the unit that freezes the libvirt guests of the system backups asks of libvirt, and nothing
// else: to connect for writing and to freeze and thaw a machine (one action for both). It is judged
// as its own user, with no group of libvirt. This rule cannot say which machines (the NixOS module
// writes it with the uuids of the profile, which libvirt gives polkit as `domain_uuid`).
polkit.addRule(function (action, subject) {
    if (subject.user != "sysdeck-backup-guest") {
        return;
    }
    if (action.id == "org.libvirt.unix.manage" ||
        action.id == "org.libvirt.api.domain.fs-freeze") {
        return polkit.Result.YES;
    }
});
