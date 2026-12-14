//! What the properties of an entry of a menu say. Every one is untrusted and optional: what is
//! wrong is left out, never an error.

use std::collections::HashMap;
use std::path::PathBuf;

use zbus::OwnedVariant;

use super::{Entry, Kind, MOST_DEPTH, MOST_IN_ALL, MOST_IN_MENU, Toggle};
use crate::image::Image;
use crate::text::clean;
use crate::theme;

/// The side of the icon of an entry, in pixels.
pub const ICON: u32 = 16;
/// The longest a shortcut is written.
const MOST_SHORTCUT: usize = 32;

pub type Properties = HashMap<String, OwnedVariant>;
pub type Layout = (i32, Properties, Vec<OwnedVariant>);

/// An entry and, to the depth allowed, what is under it. `total` counts all that were read.
pub fn entry(layout: Layout, depth: usize, total: &mut usize, themes: &[PathBuf]) -> Option<Entry> {
    let (id, properties, children) = layout;
    *total += 1;
    if *total > MOST_IN_ALL || !boolean(&properties, "visible").unwrap_or(true) {
        return None;
    }
    let mut kept = Vec::new();
    // What is below the depth read is not lost: the entry says it opens a submenu, which is
    // asked for when it is reached, see `fetch_children`.
    let cut = depth >= MOST_DEPTH && !children.is_empty();
    if depth < MOST_DEPTH {
        for child in children.into_iter().take(MOST_IN_MENU) {
            let Ok(child) = Layout::try_from(child) else {
                continue;
            };
            kept.extend(entry(child, depth + 1, total, themes));
        }
    }
    let separator = string(&properties, "type").as_deref() == Some("separator");
    let submenu = string(&properties, "children-display").as_deref() == Some("submenu");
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
        shortcut: shortcut(&properties),
        icon: if separator {
            None
        } else {
            icon(&properties, themes)
        },
        lazy: (submenu || cut) && kept.is_empty(),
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

/// The first shortcut, as `Ctrl+Shift+T`. The property is a list of lists of key names.
fn shortcut(properties: &Properties) -> String {
    let combos = properties
        .get("shortcut")
        .and_then(|v| Vec::<Vec<String>>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    let keys = combos.first().map_or_else(Vec::new, |combo| {
        combo
            .iter()
            .take(6)
            .map(|k| clean(if k == "Control" { "Ctrl" } else { k }))
            .collect()
    });
    keys.join("+").chars().take(MOST_SHORTCUT).collect()
}

/// The picture of an entry: the bytes of a PNG, or the name of an icon of the themes.
fn icon(properties: &Properties, themes: &[PathBuf]) -> Option<Image> {
    let data = properties
        .get("icon-data")
        .and_then(|v| Vec::<u8>::try_from(v.try_clone().ok()?).ok());
    if let Some(image) = data.as_deref().and_then(Image::from_png_bytes) {
        return Some(image);
    }
    theme::load(&string(properties, "icon-name")?, themes, ICON)
}

/// A label has an underscore before the letter that is its key, and two for one that stays.
pub fn label(raw: &str) -> String {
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
