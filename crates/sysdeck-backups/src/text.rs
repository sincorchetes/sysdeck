//! Text for the screen. Names come from the backups, which hold what other programs wrote: no
//! control character gets to the terminal, whatever the service says.

use rust_i18n::t;
use sysdeck_panel::human_bytes;

use crate::model::Failure;

/// `text` with every control character as a space, cut to `most` characters.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .take(most)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `text` cleaned and cut to `width` characters, then padded with spaces up to it.
pub fn fit(text: &str, width: usize) -> String {
    let mut fitted = clean(text, width);
    let missing = width.saturating_sub(fitted.chars().count());
    fitted.extend(std::iter::repeat_n(' ', missing));
    fitted
}

/// A moment as the person's clock says it, to the minute.
pub fn when(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds)
        .map(|moment| {
            moment
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| "?".into())
}

pub fn bytes(count: u64) -> String {
    human_bytes(count)
}

/// What a failure says to the person.
pub fn failure(failure: Failure) -> String {
    let key = format!("failure_{}", failure.key());
    t!(key.as_str()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_said_to_the_minute() {
        let said = when(1_700_000_000);
        assert!(said.starts_with("2023-11-1"), "{said}");
        assert_eq!(said.len(), "2023-11-14 22:13".len());
        assert_eq!(&said[10..11], " ");
        assert_eq!(&said[13..14], ":");
        assert_eq!(when(i64::MAX), "?");
    }

    #[test]
    fn controls_do_not_reach_the_screen_and_a_name_is_cut_and_padded() {
        assert_eq!(clean("a\u{1b}[31mb\n", 20), "a [31mb ");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("abcdef", 4), "abcd");
    }
}
