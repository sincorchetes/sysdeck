//! Where everything is. The units of the system use `Paths::system()`; a test or a trial on a
//! machine of its own points them elsewhere.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Paths {
    /// The journals and the locks of the runs: a folder of the user of the backups.
    pub state_dir: PathBuf,
    /// Where snapshots are mounted: a folder of root's that this user cannot enter.
    pub mount_root: PathBuf,
    pub snapshot_socket: PathBuf,
    pub mount_socket: PathBuf,
    /// The classes of ZFS, which the run reaches when its source is a dataset.
    pub zfs_snapshot_socket: PathBuf,
    pub zfs_mount_socket: PathBuf,
    /// The classes of Btrfs, which the run reaches when its source is a subvolume.
    pub btrfs_snapshot_socket: PathBuf,
    pub btrfs_mount_socket: PathBuf,
    /// In front of this program: what a run is asked on.
    pub cycle_socket: PathBuf,
    /// What each run leaves for the schedule: when a volume was last copied or tried.
    pub history: PathBuf,
    /// The volumes that may be backed up, a file of root's.
    pub volumes: PathBuf,
    /// The profile of the libvirt machines that are frozen around a snapshot, a file of root's: no file,
    /// no machine.
    pub guests: PathBuf,
    /// The socket of the unit that freezes them.
    pub guest_socket: PathBuf,
}

impl Paths {
    pub fn system() -> Self {
        Self {
            state_dir: "/run/sysdeck-backup".into(),
            mount_root: "/run/sysdeck-backup-mnt".into(),
            snapshot_socket: "/run/sysdeck-backup-snapshot.sock".into(),
            mount_socket: "/run/sysdeck-backup-mount.sock".into(),
            zfs_snapshot_socket: "/run/sysdeck-backup-zfs-snapshot.sock".into(),
            zfs_mount_socket: "/run/sysdeck-backup-zfs-mount.sock".into(),
            btrfs_snapshot_socket: "/run/sysdeck-backup-btrfs-snapshot.sock".into(),
            btrfs_mount_socket: "/run/sysdeck-backup-btrfs-mount.sock".into(),
            cycle_socket: "/run/sysdeck-backup-cycle.sock".into(),
            history: "/var/lib/sysdeck-backup".into(),
            volumes: "/etc/sysdeck/backup-volumes".into(),
            guests: "/etc/sysdeck/backup-guests".into(),
            guest_socket: "/run/sysdeck-backup-guest.sock".into(),
        }
    }
}
