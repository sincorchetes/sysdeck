//! Where only the whole system can be updated (pacman), installing while updates are pending
//! would be a partial upgrade: the new package would be built against what is not installed yet.

use sysdeck_packagekit::{Change, Daemon, Info, Package};

/// Whether the system has to be updated before this change.
pub fn update_first(daemon: &Daemon, change: &Change, updates: &[Package]) -> bool {
    daemon.whole_upgrades_only()
        && matches!(change, Change::Install(_) | Change::Replace(_))
        && updates.iter().any(|p| p.info != Info::Blocked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{daemon, package};

    #[test]
    fn only_pacman_waits_for_the_update_and_only_to_install() {
        let mut arch = daemon("arch;rolling;x86_64");
        arch.backend = "alpm".into();
        let pending = [package(Info::Normal, "glibc", "2")];
        let held = [package(Info::Blocked, "linux", "2")];
        let ids = vec![package(Info::Available, "vim", "9").id];
        let install = Change::Install(ids.clone());
        assert!(update_first(&arch, &install, &pending));
        assert!(!update_first(&arch, &install, &held));
        assert!(!update_first(&arch, &install, &[]));
        assert!(!update_first(&arch, &Change::Remove(ids), &pending));
        assert!(!update_first(
            &daemon("fedora;40;x86_64"),
            &install,
            &pending
        ));
    }
}
