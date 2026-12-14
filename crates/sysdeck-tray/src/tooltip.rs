//! What an item says when the pointer rests on it (`ToolTip`): an icon (a name or pixmaps), a
//! title and a text. All of it is untrusted like the rest.

use std::path::PathBuf;

use crate::image::Image;
use crate::item::Properties;
use crate::picture;
use crate::text::clean;
use crate::theme;

/// The side the picture of a tooltip is asked for, in pixels.
pub const ICON: u32 = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tooltip {
    pub icon: Option<Image>,
    pub title: String,
    /// What follows the title, with the markup the spec allows taken out.
    pub text: String,
}

type Raw = (String, Vec<(i32, i32, Vec<u8>)>, String, String);

/// `None` when the item says nothing: no picture, no title and no text.
pub fn read(properties: &Properties, roots: &[PathBuf]) -> Option<Tooltip> {
    let value = properties.get("ToolTip")?.try_clone().ok()?;
    let (name, pixmaps, title, text) = Raw::try_from(value).ok()?;
    let icon = picture::best(&pixmaps, ICON)
        .or_else(|| (!name.is_empty()).then(|| theme::load(&name, roots, ICON))?);
    let (title, text) = (clean(&title), clean(&unmarked(&text)));
    (icon.is_some() || !title.is_empty() || !text.is_empty()).then_some(Tooltip {
        icon,
        title,
        text,
    })
}

/// Takes out the tags (`<b>`, `<br/>`) and writes the entities the spec has as they are.
fn unmarked(text: &str) -> String {
    let mut plain = String::new();
    let mut inside = false;
    for letter in text.chars() {
        match letter {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => plain.push(letter),
            _ => {}
        }
    }
    let entities = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ];
    entities
        .iter()
        .fold(plain, |text, (entity, letter)| text.replace(entity, letter))
}

#[cfg(test)]
mod tests;
