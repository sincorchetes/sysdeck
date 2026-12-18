//! Keeping what was copied: on Wayland the clipboard holds nothing itself, the program that
//! copied has to stay and give the data to whoever pastes. This does that for programs that
//! leave right after copying, and is where the history of the clipboard will grow.

#![forbid(unsafe_code)]

use std::error::Error;
use std::io::Read;
use std::time::Duration;

use wl_clipboard_rs::copy::{ClipboardType, MimeSource, MimeType, Options, Seat, Source, clear};

/// The most that is kept: a screenshot of a very large screen is well under it.
pub const MOST: u64 = 64 * 1024 * 1024;

/// A type of content: `type/subtype` of plain characters.
pub fn is_type(text: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    };
    text.len() <= 100
        && text
            .split_once('/')
            .is_some_and(|(kind, sub)| plain(kind) && plain(sub))
}

/// All of `from`, refused if it is more than is kept or nothing at all.
pub fn take(from: impl Read) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut content = Vec::new();
    // One more than the most, to know there was more.
    from.take(MOST + 1).read_to_end(&mut content)?;
    if content.is_empty() {
        return Err("there is nothing to copy".into());
    }
    if content.len() as u64 > MOST {
        return Err("too much to keep on the clipboard".into());
    }
    Ok(content)
}

/// Puts `content` on the clipboard and stays until another program copies something else.
pub fn keep(kind: &str, content: Vec<u8>) -> Result<(), Box<dyn Error>> {
    let mut options = Options::new();
    options.foreground(true);
    options.copy(
        Source::Bytes(content.into_boxed_slice()),
        MimeType::Specific(kind.to_owned()),
    )?;
    Ok(())
}

/// What password managers put next to a secret so that clipboard histories leave it out.
pub const SECRET_HINT: &str = "x-kde-passwordManagerHint";

/// Puts a text on the clipboard as every kind of text, and stays until another program copies
/// something else. Blocks.
pub fn keep_text(text: &str) -> Result<(), Box<dyn Error>> {
    let mut options = Options::new();
    options.foreground(true);
    options.copy(
        Source::Bytes(text.as_bytes().to_vec().into_boxed_slice()),
        MimeType::Text,
    )?;
    Ok(())
}

/// What a secret is offered as: as text (`None`), and the hint that it is not to be kept.
pub fn secret_sources(text: &str) -> Vec<(Option<&'static str>, Vec<u8>)> {
    vec![
        (None, text.as_bytes().to_vec()),
        (Some(SECRET_HINT), b"secret".to_vec()),
    ]
}

/// Puts a secret on the clipboard and takes it off after `hold`, unless another program copied
/// something else by then (that is not ours to clear). Waits all that time. The copy that the
/// clipboard holds is not wiped when it goes: it is the library's.
pub fn keep_secret(text: &str, hold: Duration) -> Result<(), Box<dyn Error>> {
    let sources = secret_sources(text)
        .into_iter()
        .map(|(kind, bytes)| MimeSource {
            source: Source::Bytes(bytes.into_boxed_slice()),
            mime_type: kind.map_or(MimeType::Text, |kind| MimeType::Specific(kind.to_owned())),
        })
        .collect();
    let keeper = std::thread::spawn(move || {
        let mut options = Options::new();
        options.foreground(true);
        options.copy_multi(sources)
    });
    std::thread::sleep(hold);
    if !keeper.is_finished() {
        clear(ClipboardType::Regular, Seat::All)?;
    }
    keeper.join().map_err(|_| "the clipboard thread failed")??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::repeat;

    use super::*;

    #[test]
    fn only_a_plain_type_is_taken() {
        for good in ["image/png", "text/plain", "application/vnd.x+json"] {
            assert!(is_type(good), "{good}");
        }
        for bad in [
            "",
            "image",
            "/png",
            "image/",
            "image/p ng",
            "a/b;c",
            "a/b/c",
        ] {
            assert!(!is_type(bad), "{bad}");
        }
        assert!(!is_type(&format!("a/{}", "b".repeat(100))));
    }

    #[test]
    fn what_is_copied_is_something_and_not_too_much() {
        assert_eq!(MOST, 67_108_864);
        assert_eq!(take(&b"data"[..]).unwrap(), b"data");
        assert!(take(&b""[..]).is_err());
        assert_eq!(take(repeat(0).take(MOST)).unwrap().len() as u64, MOST);
        assert!(take(repeat(0).take(MOST + 1)).is_err());
    }

    #[test]
    fn a_secret_is_offered_as_text_and_with_the_hint_that_it_is_not_to_be_kept() {
        assert_eq!(SECRET_HINT, "x-kde-passwordManagerHint");
        let sources = secret_sources("hunter2");
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0], (None, b"hunter2".to_vec()));
        assert_eq!(sources[1], (Some(SECRET_HINT), b"secret".to_vec()));
    }
}
