//! The menu of an item, as its app serves it with `com.canonical.dbusmenu`. The bar draws it:
//! here it is only read and answered. Everything the app says is untrusted, so the depth, the
//! entries, the labels and the pictures are bounded, see [`read`].

use std::thread;

use futures_lite::future::block_on;
use zbus::{Connection, Variant};

use crate::address::Address;
use crate::host::theme_roots;
use crate::image::Image;

mod read;

pub use read::ICON;
use read::{Layout, entry};

const INTERFACE: &str = "com.canonical.dbusmenu";
/// How deep submenus go.
const MOST_DEPTH: usize = 4;
/// The most entries in one menu, and in all of them.
const MOST_IN_MENU: usize = 64;
const MOST_IN_ALL: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Separator,
}

/// What an entry that can be marked shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    Check(bool),
    Radio(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i32,
    pub label: String,
    pub kind: Kind,
    pub enabled: bool,
    pub toggle: Option<Toggle>,
    /// The keys that do the same from outside the menu, as `Ctrl+Q`; empty if none.
    pub shortcut: String,
    pub icon: Option<Image>,
    /// What opens when it is chosen: empty for an entry that does something.
    pub children: Vec<Entry>,
    /// It opens a submenu that the app fills only when asked, see [`fetch_children`].
    pub lazy: bool,
}

/// Reads the menu at `path` of `address`. `None` if the app does not answer as a menu does.
pub async fn fetch(connection: &Connection, address: &Address, path: &str) -> Option<Entry> {
    layout(connection, address, path, 0, -1).await
}

/// Reads what is under the entry `id`, for a submenu that the app fills when it is about to be
/// shown. `None` if the app does not answer.
pub async fn fetch_children(
    connection: &Connection,
    address: &Address,
    path: &str,
    id: i32,
) -> Option<Vec<Entry>> {
    layout(connection, address, path, id, 1)
        .await
        .map(|e| e.children)
}

async fn layout(
    connection: &Connection,
    address: &Address,
    path: &str,
    id: i32,
    depth: i32,
) -> Option<Entry> {
    let name = Some(address.name.as_str());
    // Many apps fill a menu only when told it is about to be shown; not all know the call.
    let _ = connection
        .call_method(name, path, Some(INTERFACE), "AboutToShow", &(id,))
        .await;
    let body = (id, depth, Vec::<String>::new());
    let reply = connection
        .call_method(name, path, Some(INTERFACE), "GetLayout", &body)
        .await
        .ok()?;
    let (_, layout) = reply.body().deserialize::<(u32, Layout)>().ok()?;
    entry(layout, 0, &mut 0, &theme_roots())
}

/// Tells the app that the entry `id` was chosen. It does not wait for the answer.
pub fn click(connection: &Connection, address: &Address, path: &str, id: i32) {
    let (connection, address, path) = (connection.clone(), address.clone(), path.to_owned());
    thread::spawn(move || {
        let body = (id, "clicked", Variant::from(0_i32), 0_u32);
        let call = connection.call_method(
            Some(address.name.as_str()),
            path.as_str(),
            Some(INTERFACE),
            "Event",
            &body,
        );
        if let Err(error) = block_on(call) {
            eprintln!("sysdeck-tray: the menu did not take the click: {error}");
        }
    });
}

#[cfg(test)]
mod tests;
