//! The web address under a cell, for a click that opens it.
//!
//! What the screen shows came from a program, so it is untrusted: only `http` and `https`
//! are taken, bounded and free of control characters, and the address is never read by a
//! shell.

use crate::screen::Screen;

/// The longest address that is opened; a longer one is more likely text than a link.
pub const MAX_LEN: usize = 2048;

/// What ends an address on the screen, besides a blank: the quotes and brackets that
/// usually wrap one.
const DELIMITERS: &str = "<>\"'`";
/// What follows an address in a sentence without being part of it.
const TRAILING: &str = ".,;:!?";
const OPENING: &str = "([{";

/// Whether `url` may be handed to the program that opens addresses.
pub fn is_openable(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    url.len() <= MAX_LEN
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
        && rest.is_some_and(|rest| rest.chars().next().is_some_and(|c| c.is_alphanumeric()))
}

fn is_delimiter(contents: &str) -> bool {
    contents
        .chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || DELIMITERS.contains(c))
}

/// The address under `(row, col)` of the rows now shown, if the text there is one.
pub fn link_at(screen: &Screen, row: u16, col: u16) -> Option<String> {
    let view = screen.view();
    let cell = |col: u16| view.cell(row, col).map(|c| c.contents());
    let stops = |col: u16| cell(col).is_none_or(is_delimiter);
    if stops(col) {
        return None;
    }
    let mut first = col;
    while first > 0 && !stops(first - 1) {
        first -= 1;
    }
    let mut last = col;
    while !stops(last + 1) {
        last += 1;
    }
    let word: String = (first..=last).filter_map(cell).collect();
    let url = trimmed(&word);
    is_openable(url).then(|| url.to_string())
}

/// Without the brackets that opened before it and the punctuation, and the closing
/// bracket, that the sentence put after it.
fn trimmed(word: &str) -> &str {
    let mut url = word.trim_start_matches(|c| OPENING.contains(c));
    loop {
        let before = url;
        url = url.trim_end_matches(|c| TRAILING.contains(c));
        for (close, open) in [(')', '('), (']', '['), ('}', '{')] {
            if url.ends_with(close) && url.matches(close).count() > url.matches(open).count() {
                url = &url[..url.len() - 1];
            }
        }
        if url == before {
            return url;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Size;

    fn at(text: &str, col: u16) -> Option<String> {
        let mut screen = Screen::new(Size::clamped(2, 60));
        screen.feed(text.as_bytes());
        link_at(&screen, 0, col)
    }

    #[test]
    fn an_address_is_found_from_any_of_its_cells() {
        let text = "see https://example.org/a?b=1#c now";
        for col in 4..=30 {
            assert_eq!(
                at(text, col).as_deref(),
                Some("https://example.org/a?b=1#c")
            );
        }
    }

    #[test]
    fn what_is_not_the_address_gives_nothing() {
        let text = "see https://example.org now";
        assert_eq!(at(text, 0), None);
        assert_eq!(at(text, 3), None);
        assert_eq!(at(text, 24), None);
        assert_eq!(at(text, 50), None);
        assert_eq!(at(text, 200), None);
    }

    #[test]
    fn plain_http_is_taken_too() {
        assert_eq!(at("http://a.io", 3).as_deref(), Some("http://a.io"));
    }

    #[test]
    fn the_punctuation_of_a_sentence_is_left_out() {
        for (text, url) in [
            ("(https://a.io/x)", "https://a.io/x"),
            ("https://a.io/x.", "https://a.io/x"),
            ("https://a.io/x,", "https://a.io/x"),
            ("[https://a.io/x]!", "https://a.io/x"),
            ("<https://a.io/x>", "https://a.io/x"),
            ("\"https://a.io/x\"", "https://a.io/x"),
            ("https://a.io/x?!", "https://a.io/x"),
        ] {
            assert_eq!(at(text, 6).as_deref(), Some(url), "{text}");
        }
    }

    #[test]
    fn a_bracket_that_belongs_to_the_address_stays() {
        let wiki = "https://en.wikipedia.org/wiki/Rust_(language)";
        assert_eq!(at(wiki, 10).as_deref(), Some(wiki));
        assert_eq!(
            at(&format!("({wiki})"), 10).as_deref(),
            Some(wiki),
            "wrapped in a sentence"
        );
    }

    #[test]
    fn only_web_addresses_are_taken() {
        for text in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ftp://a.io/x",
            "-https://a.io",
            "https://",
            "https:// a",
            "example.org",
        ] {
            assert_eq!(at(text, 4), None, "{text}");
        }
    }

    #[test]
    fn what_is_openable_is_bounded_and_clean() {
        assert!(is_openable("https://a.io"));
        assert!(!is_openable("https://a.io/\u{7}"));
        assert!(!is_openable("https://a.io/ b"));
        assert!(!is_openable("https://a.io/\n"));
        let longest = format!("https://a.io/{}", "x".repeat(MAX_LEN - 13));
        assert!(is_openable(&longest));
        assert!(!is_openable(&format!("{longest}x")));
    }

    #[test]
    fn an_address_that_reaches_the_edge_of_the_screen_is_whole() {
        let mut screen = Screen::new(Size::clamped(1, 12));
        screen.feed(b"https://a.io");
        assert_eq!(link_at(&screen, 0, 11).as_deref(), Some("https://a.io"));
        assert_eq!(link_at(&screen, 0, 0).as_deref(), Some("https://a.io"));
    }

    #[test]
    fn the_row_asked_is_the_one_read() {
        let mut screen = Screen::new(Size::clamped(2, 30));
        screen.feed(b"one\r\nhttps://a.io/two");
        assert_eq!(link_at(&screen, 0, 1), None);
        assert_eq!(link_at(&screen, 1, 8).as_deref(), Some("https://a.io/two"));
    }
}
