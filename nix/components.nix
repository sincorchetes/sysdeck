{ config, lib }:

# What has to be compiled for the options that are on: the crates of the package, and the panels
# of the dashboard. Nothing is built that nobody asked for. A new binary adds one line here.
let
  tui = config.programs.sysdeck;
  services = config.services.sysdeckd;

  # The panels are the features of `crates/sysdeck`, read from its `Cargo.toml` so that a new
  # panel cannot be forgotten here.
  panels = (builtins.fromTOML (builtins.readFile ../crates/sysdeck/Cargo.toml)).features.default;
  panelsOn = lib.filter (name: tui.modules.${name}) panels;

  wanted = [
    # The window and the window manager open `sysdeck` in a terminal of theirs.
    { crate = "sysdeck"; on = tui.enable || tui.window.enable || tui.wm.enable; }
    { crate = "sysdeckd"; on = services.enable; }
    { crate = "sysdeck-signalsd"; on = services.signals.enable; }
    { crate = "sysdeck-priorityd"; on = services.priority.enable; }
    { crate = "sysdeck-powerd"; on = services.power.enable; }
    { crate = "sysdeck-fand"; on = services.fans.enable; }
    { crate = "sysdeck-gpud"; on = services.gpu.enable; }
    { crate = "sysdeck-zfsd"; on = services.zfs.enable; }
    # The service, the program of a run and the program of the two classes (`sysdeck-backup-run`,
    # which comes with the commands of LVM).
    { crate = "sysdeck-backupd"; on = services.backups.enable; }
    { crate = "sysdeck-backup-cycle"; on = services.backups.enable; }
    { crate = "sysdeck-backup-lvm"; on = services.backups.enable; }
    # The program of the two classes of ZFS (`sysdeck-backup-run-zfs`), only if they are asked for.
    { crate = "sysdeck-backup-zfs-run"; on = services.backups.enable && services.backups.zfs.enable; }
    # The program of the two classes of Btrfs (`sysdeck-backup-run-btrfs`), only if they are asked for.
    { crate = "sysdeck-backup-btrfs-run"; on = services.backups.enable && services.backups.btrfs.enable; }
    # The unit that freezes the libvirt guests around a snapshot (`sysdeck-backup-guest-run`), only if
    # there is a machine to freeze.
    { crate = "sysdeck-backup-guest-run"; on = services.backups.enable && services.backups.quiesce.domains != { }; }
    # The class that copies a snapshot to the repository, and the tool that makes the repository.
    { crate = "sysdeck-backup-capture"; on = services.backups.enable; }
    # The tool that root runs once to put the key in custody (`systemd-creds` comes with systemd).
    { crate = "sysdeck-backup-custody"; on = services.backups.enable; }
    # The calendar: a timer starts it every hour (`sysdeck-backup-scheduled.timer`).
    { crate = "sysdeck-backup-schedule"; on = services.backups.enable; }
    # The service of the session that follows the backups for the user (`sysdeck-backup-watch.service`).
    { crate = "sysdeck-backup-watch"; on = services.backups.enable && services.backups.watch.enable; }
    { crate = "sysdeck-keyringd"; on = tui.keyring.enable; }
    # `sysdeck-owners-probe`, which the keyring, the clipboard, the printing service and the backups watch start before
    # they confine themselves: it has to sit in the same folder as the program that starts it.
    { crate = "sysdeck-owners"; on = tui.keyring.enable || tui.clipboard.enable || tui.printing.enable || (services.backups.enable && services.backups.watch.enable); }
    { crate = "sysdeck-printingd"; on = tui.printing.enable; }
    { crate = "sysdeck-sessiond"; on = tui.wm.session.enable; }
    { crate = "sysdeck-clipboardd"; on = tui.clipboard.enable; }
    # The program that a timer of the user runs to make the index of the Finder.
    { crate = "sysdeck-finder-scan"; on = tui.finder.enable; }
    # The program that runs `xwayland-satellite` confined with Landlock (`programs.sysdeck.wm.xwayland.confine`).
    { crate = "sysdeck-xwayland-confine"; on = tui.wm.enable && tui.wm.xwayland.enable && tui.wm.xwayland.confine.enable; }
    { crate = "sysdeck-sysctld"; on = services.sysctl.enable; }
    { crate = "sysdeck-logindd"; on = services.logind.enable; }
  ];
in
{
  crates = map (w: w.crate) (lib.filter (w: w.on) wanted);
  # `null` when every panel is on: the package is then built with the default features, as it
  # always was.
  panels = if panelsOn == panels then null else panelsOn;
  inherit panelsOn;
  allPanels = panels;
}
