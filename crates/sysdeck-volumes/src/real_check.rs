//! Checks of the tabs against a real system. **They change real disks** and are only for the
//! virtual machine of `nix/tests/volumes.nix`, which gives them empty virtual disks, a real
//! UDisks2, polkit, the real services of sysdeck, and the real `zpool`, `zfs`, `mkfs.btrfs` and
//! `cryptsetup`. Each step prints `PASS` or `FAIL` and what it saw, so that what the fakes could
//! not say is read from the output.

use std::{fmt::Display, time::Duration};

use crate::{
    blocks::Blocks,
    candidates::{Pinned, offered},
    udisks::{Conn, Trouble},
};

mod btrfs;
mod luks;
mod lvm;
mod raid;
mod tui;
mod tui_btrfs;
mod tui_zfs;
mod zfs;

/// How long a change takes to show in what UDisks2 and ZFS say.
const SETTLE: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct Report {
    failed: Vec<String>,
}

impl Report {
    pub fn check(&mut self, name: &str, ok: bool, saw: impl Display) {
        if ok {
            println!("PASS {name}");
        } else {
            println!("FAIL {name}: {saw}");
            self.failed.push(name.to_owned());
        }
    }

    /// A step that is to work: what it says if it does not.
    pub fn step<T, E: Display>(&mut self, name: &str, result: Result<T, E>) -> Option<T> {
        match result {
            Ok(value) => {
                println!("PASS {name}");
                Some(value)
            }
            Err(error) => {
                println!("FAIL {name}: {error}");
                self.failed.push(name.to_owned());
                None
            }
        }
    }

    /// A step that is to be refused.
    pub fn refused<T, E: Display>(&mut self, name: &str, result: Result<T, E>) {
        match result {
            Err(error) => println!("PASS {name} (refused: {error})"),
            Ok(_) => self.check(name, false, "it was done and was to be refused"),
        }
    }

    pub fn failed(&self) -> &[String] {
        &self.failed
    }
}

pub async fn settle() {
    tokio::time::sleep(SETTLE).await;
}

/// The disks UDisks2 describes now.
pub async fn blocks(conn: &Conn) -> Result<Blocks, Trouble> {
    Ok(Blocks::of(&conn.objects().await?))
}

/// The device `name` (`/dev/vdb`) as it is offered for a pool or a filesystem, if it is.
pub async fn offered_pin(conn: &Conn, device: &str) -> Result<Pinned, String> {
    let blocks = blocks(conn).await.map_err(|e| format!("{e:?}"))?;
    offered(&blocks)
        .into_iter()
        .map(|(pin, _)| pin)
        .find(|pin| pin.device == device)
        .ok_or_else(|| format!("{device} is not offered as a free disk"))
}

/// The place of `device` among the free disks the forms offer, which is the order of their rows.
pub async fn candidate_index(conn: &Conn, device: &str) -> Result<usize, String> {
    let blocks = blocks(conn).await.map_err(|e| format!("{e:?}"))?;
    let found = offered(&blocks)
        .iter()
        .position(|(pin, _)| pin.device == device);
    found.ok_or_else(|| format!("{device} is not offered as a free disk"))
}

/// Runs the checks named, each with the devices it is given; true if every step passed.
pub async fn run(which: &str, devices: &[String]) -> bool {
    let mut report = Report::default();
    match which {
        "btrfs" => btrfs::run(&mut report, devices).await,
        "zfs" => zfs::run(&mut report, devices).await,
        "luks" => luks::run(&mut report, devices).await,
        "raid" => raid::run(&mut report, devices).await,
        "lvm" => lvm::run(&mut report, devices).await,
        "tui-btrfs" => tui_btrfs::run(&mut report, devices).await,
        "tui-zfs" => tui_zfs::run(&mut report, devices).await,
        other => report.check("a check that exists", false, other),
    }
    println!("{} failed: {:?}", report.failed().len(), report.failed());
    report.failed().is_empty()
}

/// What `find` finds, waited for up to half a minute: what UDisks2 shows of LVM and of arrays
/// comes a moment after the change, and the tab reads again every few seconds.
pub async fn eventually<T, F>(find: impl Fn() -> F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    for _ in 0..20 {
        if let Ok(found) = find().await {
            return Ok(found);
        }
        settle().await;
    }
    find().await
}
