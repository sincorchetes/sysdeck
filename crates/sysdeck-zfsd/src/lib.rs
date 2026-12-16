//! Managing ZFS pools, datasets and snapshots, in two programs. `sysdeck-zfsd` is on D-Bus,
//! holds no privilege and decides who may ask; `sysdeck-zfs-run` runs `zpool` and `zfs` as root
//! and cannot reach D-Bus or systemd. See `docs/design/volumes.md`.

pub mod runner;
pub mod service;
pub mod worker;
