//! The Volumes panel: arrays of disks (RAID), logical volumes (LVM), Btrfs and ZFS, over
//! `org.freedesktop.UDisks2`, which asks polkit itself for each change.

use rust_i18n::t;
use sysdeck_panel::{PanelView, Tabbed};

mod blocks;
mod btrfs;

mod candidates;
mod confirm;
mod format;
mod job;
mod lvm;
mod props;
mod raid;
mod safety;
mod storage;
mod udisks;
mod zfs;

/// Checks of every tab against a real system, run inside a virtual machine (`nix/tests/volumes.nix`).
#[cfg(feature = "real-check")]
pub mod real_check;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "volumes";

pub fn panel() -> Box<dyn PanelView> {
    let tabs: Vec<Box<dyn PanelView>> = vec![
        Box::new(raid::RaidPanel::new()),
        Box::new(lvm::LvmPanel::new()),
        Box::new(btrfs::BtrfsPanel::new()),
        Box::new(zfs::ZfsPanel::new()),
    ];
    Box::new(Tabbed::new(ID, || t!("title"), "\u{f1c0}", tabs))
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(t!("title", locale = "en-US"), "Volumes");
        assert_eq!(t!("title", locale = "es-ES"), "Volúmenes");
    }

    #[test]
    fn its_first_tab_is_the_arrays() {
        assert_eq!(raid::ID, "raid");
        assert!(
            ["raid", "lvm", "btrfs", "zfs"]
                .iter()
                .all(|tab| panel().owns(tab))
        );
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
