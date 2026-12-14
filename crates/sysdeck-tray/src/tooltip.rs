//! What an item says when the pointer rests on it (`ToolTip`): an icon name, pixmaps, a title
//! and a text. Only the title and the text are used, and the text is untrusted like the rest.

use crate::item::Properties;
use crate::text::clean;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tooltip {
    pub title: String,
    /// What follows the title, with the markup the spec allows taken out.
    pub text: String,
}

type Raw = (String, Vec<(i32, i32, Vec<u8>)>, String, String);

/// `None` when the item says nothing, or both are empty.
pub fn read(properties: &Properties) -> Option<Tooltip> {
    let value = properties.get("ToolTip")?.try_clone().ok()?;
    let (_, _, title, text) = Raw::try_from(value).ok()?;
    let (title, text) = (clean(&title), clean(&unmarked(&text)));
    (!title.is_empty() || !text.is_empty()).then_some(Tooltip { title, text })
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
mod tests {
    use zbus::{OwnedVariant, Variant};

    use super::*;

    fn properties(title: &str, text: &str) -> Properties {
        let raw: Raw = (String::new(), Vec::new(), title.to_owned(), text.to_owned());
        let value = OwnedVariant::try_from(Variant::from(raw)).unwrap();
        Properties::from([("ToolTip".to_owned(), value)])
    }

    #[test]
    fn the_title_and_the_text_are_read_and_the_markup_goes() {
        let tip = read(&properties(
            "Chat",
            "<b>3</b> new &amp; <i>unread</i><br/>messages",
        ))
        .unwrap();
        assert_eq!(tip.title, "Chat");
        assert_eq!(tip.text, "3 new & unreadmessages");
    }

    #[test]
    fn what_is_empty_or_not_a_tooltip_is_none() {
        assert_eq!(read(&properties("", "")), None);
        assert_eq!(read(&Properties::new()), None);
        let wrong = Properties::from([(
            "ToolTip".to_owned(),
            OwnedVariant::try_from(Variant::from("no")).unwrap(),
        )]);
        assert_eq!(read(&wrong), None);
    }

    #[test]
    fn a_text_is_made_safe_and_short() {
        let tip = read(&properties("a\u{1b}b", &"x".repeat(500))).unwrap();
        assert_eq!(tip.title, "ab");
        assert_eq!(tip.text.chars().count(), crate::text::MOST);
    }
}
