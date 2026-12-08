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
