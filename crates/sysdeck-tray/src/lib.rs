//! The tray of the session, for the bar: the apps register their icons with the
//! StatusNotifier watcher (served here if no one else does), and this follows them. Everything
//! an app says is untrusted, so what is kept is bounded and has no control characters.

#![forbid(unsafe_code)]

mod address;
mod host;
mod image;
mod item;
mod menu;
mod picture;
mod text;
mod theme;
mod tooltip;
mod watcher;

use std::thread;

use futures_lite::future::block_on;
use zbus::Connection;

pub use address::Address;
pub use image::Image;
pub use item::{Item, Status, WANTED};
pub use menu::{
    Entry, ICON as MENU_ICON, Kind, Toggle, click as click_menu, fetch as fetch_menu,
    fetch_children as fetch_menu_children,
};
pub use tooltip::{ICON as TOOLTIP_ICON, Tooltip};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Added(Item),
    /// Its icon, title or state changed.
    Changed(Item),
    Removed(Address),
}

/// What the user asks of an item with the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Activate,
    SecondaryActivate,
    ContextMenu,
}

impl Action {
    fn method(self) -> &'static str {
        match self {
            Self::Activate => "Activate",
            Self::SecondaryActivate => "SecondaryActivate",
            Self::ContextMenu => "ContextMenu",
        }
    }
}

/// Tells what the items do, those already there first, on a thread of its own, until `on`
/// says false.
pub fn follow(connection: Connection, on: impl FnMut(Event) -> bool + Send + 'static) {
    thread::spawn(move || {
        if let Err(error) = block_on(host::listen(&connection, on)) {
            eprintln!("sysdeck-tray: items are not followed: {error}");
        }
    });
}

/// Asks the app of `address` to do `action`, with the pointer at `x`, `y` of the screen. It
/// does not wait for the answer: an app that hangs only loses its click.
pub fn ask(connection: &Connection, address: &Address, action: Action, x: i32, y: i32) {
    let (connection, address) = (connection.clone(), address.clone());
    thread::spawn(move || {
        let at = (x, y);
        let call = connection.call_method(
            Some(address.name.as_str()),
            address.path.as_str(),
            Some("org.kde.StatusNotifierItem"),
            action.method(),
            &at,
        );
        if let Err(error) = block_on(call) {
            eprintln!("sysdeck-tray: {} was not taken: {error}", action.method());
        }
    });
}

#[cfg(test)]
mod tests;
