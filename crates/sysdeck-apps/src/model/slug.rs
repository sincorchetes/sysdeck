//! The part of a unit name that comes from the name of an application.
//!
//! A systemd unit name is made of ASCII letters, digits and a few signs, and the names of
//! applications are not: `Prueba gráfica`, `Ñandú`, `Блокнот`, `日本語`, `メモ帳`, `메모장`, `🎮`.
//! So every character is written in ASCII by `any_ascii`, which has a table for all of
//! Unicode (accents drop, `ß` is `ss`, Cyrillic and Greek are romanized, Chinese is written
//! in pinyin, kana and hangul as they sound, an emoji by its name), and then only letters and
//! digits are kept, in lowercase: whatever else it wrote (spaces, punctuation, the colons
//! around an emoji name) is a separator, like a space. The real name is still the description
//! of the unit, which can hold any text.
//!
//! What the table writes for a character is a compiled-in constant of a few characters at
//! most, so nothing a name says can make the result anything but letters, digits and `-`.

use any_ascii::any_ascii_char;

/// The longest part of a unit name that an application name makes.
const MAX_SLUG: usize = 28;

/// Converts an application name or ID into a safe systemd unit name component (`[a-z0-9-]+`, at
/// most 28 characters, never starting or ending with `-`). `app` if nothing of it is left.
pub fn unit_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = true;
    for ch in name.chars() {
        let mut ascii = [0; 4];
        let plain = if ch.is_ascii() {
            &*ch.encode_utf8(&mut ascii)
        } else {
            any_ascii_char(ch)
        };
        // An accent on its own, or a character with no table, writes nothing: it neither is
        // a letter nor splits a word. Nor does the apostrophe or the quote that stands for a
        // letter with no sound of its own (the Russian hard and soft signs), though the same
        // sign in a name as it was typed does split it (`Joe's` is `joe-s`).
        let signs_of_sound = |c: &char| ch.is_ascii() || !matches!(c, '\'' | '"');
        for letter in plain.chars().filter(signs_of_sound) {
            if letter.is_ascii_alphanumeric() {
                slug.push(letter.to_ascii_lowercase());
                prev_dash = false;
            } else if !prev_dash {
                slug.push('-');
                prev_dash = true;
            }
        }
        // A long name is not read to its end.
        if slug.len() >= MAX_SLUG {
            break;
        }
    }
    slug.truncate(MAX_SLUG);
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "app".into()
    } else {
        slug.to_owned()
    }
}

#[cfg(test)]
mod tests;
