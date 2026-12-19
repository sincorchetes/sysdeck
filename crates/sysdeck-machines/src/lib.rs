//! The panel of the virtual machines of libvirt: the list with their states, a detail read from the
//! XML of each, and the actions on one machine, for the two connections of libvirt
//! (`docs/design/machines.md`, steps 6, 7 and 12). The session connection goes through libvirt-dbus
//! and the system one through our own client of the socket of libvirtd, where polkit decides for
//! the user who asks. They are never mixed: one is on screen, and a key (`c`) changes it. Reading
//! goes on only while the panel is on screen, and only the connection that is shown.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use std::sync::Arc;
use sysdeck_libvirt_dbus::DbusHypervisor;
use sysdeck_libvirt_rpc::RpcHypervisor;
use sysdeck_panel::PanelView;

mod connections;
mod detail;
mod draw;
mod job;
mod notice;
mod panel;
mod text;
mod work;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "machines";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(connections::Machines::new(
        Arc::new(DbusHypervisor::session()),
        Arc::new(RpcHypervisor::system()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_i18n::t;
    use sysdeck_libvirt::DomainState;
    use sysdeck_machine_xml::LockReason;
    use sysdeck_testutil::assert_same_keys;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(panel.icon(), "\u{f2d2}");
        assert_eq!(t!("title", locale = "en-US"), "Machines");
        assert!(!t!("title", locale = "es-ES").contains("title"));
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }

    #[test]
    fn every_state_and_every_lock_reason_has_a_text_in_both_languages() {
        let states = (0..=7).map(|c| DomainState::from_code(c).unwrap());
        let mut keys: Vec<String> = states.map(|s| format!("state_{}", s.key())).collect();
        keys.extend(
            [
                LockReason::QemuNamespace,
                LockReason::Hostdev,
                LockReason::BlockDisk,
                LockReason::SeclabelNone,
                LockReason::LaunchSecurity,
                LockReason::LockedMemory,
                LockReason::Script,
                LockReason::EthernetCard,
                LockReason::HostCharDevice,
                LockReason::ExposedGraphics,
                LockReason::SysdeckMetadata,
            ]
            .map(|reason| reason.code().to_owned()),
        );
        for key in keys {
            for locale in ["en-US", "es-ES"] {
                let text = t!(key.as_str(), locale = locale);
                assert!(
                    !text.contains(&key) && !text.is_empty(),
                    "{key} in {locale}"
                );
            }
        }
    }
}
