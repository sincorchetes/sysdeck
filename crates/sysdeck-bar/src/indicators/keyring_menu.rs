//! The menu of the keyring indicator: lock it, or open the box that finds a password. Unlocking
//! is not here: the keyring asks for its password in its own window when something needs it open,
//! and the bar is not one of the programs that may call it.

use futures_lite::future::block_on;
use rust_i18n::t;
use sysdeck_core::keyring::KeyringProxy;
use sysdeck_tray::Entry;
use zbus::Connection;

use super::{
    entries::{entry, root_of},
    window,
};
use crate::menu::Pins;

pub const LOCK: i32 = 1;
pub const SEARCH: i32 = 2;

/// The menu: *Lock*, which only does something while the keyring is open, and *Search*.
pub fn build(unlocked: bool) -> (Entry, Pins) {
    let lock = Entry {
        enabled: unlocked,
        ..entry(LOCK, t!("bar.keyring_lock").into_owned())
    };
    let search = entry(SEARCH, t!("bar.keyring_search").into_owned());
    (root_of(vec![search, lock]), Pins::None)
}

/// Whether the keyring is open now, and the menu for it. `None` when the bus does not answer.
pub fn read() -> Option<(Entry, Pins)> {
    block_on(async {
        let connection = Connection::session().await.ok()?;
        let (_, unlocked) = KeyringProxy::new(&connection)
            .await
            .ok()?
            .status()
            .await
            .ok()?;
        Some(build(unlocked))
    })
}

/// The entry `id` was chosen. Says whether something was done.
pub fn click(id: i32) -> bool {
    click_with(id, lock, window::open_search)
}

fn click_with(id: i32, lock: impl FnOnce() -> bool, search: impl FnOnce() -> bool) -> bool {
    match id {
        LOCK => lock(),
        SEARCH => search(),
        _ => false,
    }
}

fn lock() -> bool {
    block_on(async {
        let connection = Connection::session().await.ok()?;
        KeyringProxy::new(&connection).await.ok()?.lock().await.ok()
    })
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_searches_and_locks_and_locks_only_an_open_keyring() {
        rust_i18n::set_locale("en-US");
        let (root, pins) = build(true);
        assert_eq!(pins, Pins::None);
        let by_id = |id| root.children.iter().find(|e| e.id == id).unwrap();
        assert!(by_id(LOCK).enabled && by_id(SEARCH).enabled);
        assert_eq!(by_id(LOCK).label, "Lock the keyring");
        assert_eq!(by_id(SEARCH).label, "Search the keyring…");
        let (closed, _) = build(false);
        assert!(
            !closed
                .children
                .iter()
                .find(|e| e.id == LOCK)
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn each_entry_does_its_own_thing_and_says_whether_it_was_done() {
        assert!(click_with(LOCK, || true, || false));
        assert!(!click_with(LOCK, || false, || true));
        assert!(click_with(SEARCH, || false, || true));
        assert!(!click_with(SEARCH, || true, || false));
    }

    #[test]
    fn anything_else_is_not_an_entry_of_the_menu() {
        assert!(!click_with(0, || true, || true));
        assert!(!click_with(3, || true, || true));
        assert!(!click(0));
        assert!(!click(3));
        assert!(!click(-1));
    }
}
