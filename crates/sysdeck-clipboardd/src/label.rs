//! What the menu says of an entry: the start of a text, or `IMAGE` and its size. What was copied
//! comes from outside, so it is cut, and cleaned of what could change how a line is drawn.

use crate::history::Content;

/// The most characters of a text a line shows.
pub const LONGEST: usize = 48;

/// The label of an entry: a text cut, its line breaks shown (`⏎`), its other control characters
/// turned into spaces and what changes how a line is drawn without being seen taken out; or
/// `IMAGE` with the size when it can be read from the file. A line break shown as a space made a
/// text of two lines look like one, and the marks of direction made it look like another: what is
/// put back is the whole text, so the label must not hide what it holds (finding A-53).
pub fn of(content: &Content) -> String {
    match content {
        Content::Text(text) => preview(text),
        Content::Image { bytes, .. } => match png_size(bytes) {
            Some((width, height)) => format!("IMAGE {width}×{height}"),
            None => "IMAGE".to_owned(),
        },
    }
}

fn preview(text: &str) -> String {
    let mut line = String::new();
    let mut count = 0;
    for c in text.trim().chars() {
        if count == LONGEST {
            line.push('…');
            break;
        }
        // A line ends with `\n`, or with `\r\n`: one sign for it.
        if sysdeck_core::shown::is_hidden(c) || c == '\r' {
            continue;
        }
        let c = match c {
            '\n' => '⏎',
            c if c.is_control() => ' ',
            c => c,
        };
        if c == ' ' && line.ends_with(' ') {
            continue;
        }
        line.push(c);
        count += 1;
    }
    line
}

/// The width and the height of a PNG, from its first chunk (`IHDR`), which comes right after
/// the eight bytes of the signature. Anything else is not a size.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
    let header = bytes.get(..24)?;
    if header[..8] != SIGNATURE || &header[12..16] != b"IHDR" {
        return None;
    }
    let word = |at: usize| {
        u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let (width, height) = (word(16), word(20));
    (width > 0 && height > 0).then_some((width, height))
}

#[cfg(test)]
mod tests;
