//! The menu of an item, as its app serves it with `com.canonical.dbusmenu`. The bar draws it:
//! here it is only read and answered. Everything the app says is untrusted, so the depth, the
//! entries and the labels are bounded and the labels have no control characters.

use std::collections::HashMap;
use std::thread;

use futures_lite::future::block_on;
use zbus::{Connection, OwnedVariant, Variant};

use crate::address::Address;
use crate::text::clean;

const INTERFACE: &str = "com.canonical.dbusmenu";
/// How deep submenus go.
const MOST_DEPTH: usize = 4;
/// The most entries in one menu, and in all of them.
const MOST_IN_MENU: usize = 64;
const MOST_IN_ALL: usize = 256;

type Properties = HashMap<String, OwnedVariant>;
type Layout = (i32, Properties, Vec<OwnedVariant>);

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
    /// What opens when it is chosen: empty for an entry that does something.
    pub children: Vec<Entry>,
}

/// Reads the menu at `path` of `address`. `None` if the app does not answer as a menu does.
pub async fn fetch(connection: &Connection, address: &Address, path: &str) -> Option<Entry> {
    let name = Some(address.name.as_str());
    // Many apps fill the menu only when told it is about to be shown; not all know the call.
    let _ = connection
        .call_method(name, path, Some(INTERFACE), "AboutToShow", &(0_i32,))
        .await;
    let body = (0_i32, -1_i32, Vec::<String>::new());
    let reply = connection
        .call_method(name, path, Some(INTERFACE), "GetLayout", &body)
        .await
        .ok()?;
    let (_, layout) = reply.body().deserialize::<(u32, Layout)>().ok()?;
    entry(layout, 0, &mut 0)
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

fn entry(layout: Layout, depth: usize, total: &mut usize) -> Option<Entry> {
    let (id, properties, children) = layout;
    *total += 1;
    if *total > MOST_IN_ALL || !boolean(&properties, "visible").unwrap_or(true) {
        return None;
    }
    let mut kept = Vec::new();
    if depth < MOST_DEPTH {
        for child in children.into_iter().take(MOST_IN_MENU) {
            let Ok(child) = Layout::try_from(child) else {
                continue;
            };
            kept.extend(entry(child, depth + 1, total));
        }
    }
    let separator = string(&properties, "type").as_deref() == Some("separator");
    Some(Entry {
        id,
        label: label(&string(&properties, "label").unwrap_or_default()),
        kind: if separator {
            Kind::Separator
        } else {
            Kind::Normal
        },
        enabled: boolean(&properties, "enabled").unwrap_or(true),
        toggle: toggle(&properties),
        children: kept,
    })
}

fn string(properties: &Properties, key: &str) -> Option<String> {
    String::try_from(properties.get(key)?.try_clone().ok()?).ok()
}

fn boolean(properties: &Properties, key: &str) -> Option<bool> {
    bool::try_from(properties.get(key)?.try_clone().ok()?).ok()
}

fn toggle(properties: &Properties) -> Option<Toggle> {
    let on = properties
        .get("toggle-state")
        .and_then(|v| i32::try_from(v.try_clone().ok()?).ok())
        == Some(1);
    match string(properties, "toggle-type")?.as_str() {
        "checkmark" => Some(Toggle::Check(on)),
        "radio" => Some(Toggle::Radio(on)),
        _ => None,
    }
}

/// A label has an underscore before the letter that is its key, and two for one that stays.
fn label(raw: &str) -> String {
    let mut shown = String::new();
    let mut letters = raw.chars();
    while let Some(letter) = letters.next() {
        if letter != '_' {
            shown.push(letter);
        } else if let Some(next) = letters.next() {
            shown.push(next);
        }
    }
    clean(&shown)
}

#[cfg(test)]
mod tests;
