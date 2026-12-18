//! The one function every text that comes from IPP goes through before it is drawn or logged.
//!
//! Controls (C0, DEL, C1, line and paragraph separators) become U+FFFD, so a job named
//! `ESC ] 52 ; ...` is shown as text and never reaches the terminal as a sequence. Bidi and
//! zero-width format characters are removed. The result is cut by display columns.

use std::fmt;

const REPLACEMENT: char = '\u{FFFD}';
const ELLIPSIS: char = '\u{2026}';

/// A text that went through [`sanitize`]: the type is the proof.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SafeText(String);

impl SafeText {
    /// Sanitizes `raw` and cuts it to `max_width` columns.
    pub fn new(raw: &str, max_width: usize) -> Self {
        Self(sanitize(raw, max_width))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for SafeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Replaces controls, drops format characters and cuts to `max_width` columns, ending in an
/// ellipsis when something was cut. Reads no more of `raw` than the cut needs.
pub fn sanitize(raw: &str, max_width: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    let mut room_for_ellipsis = 0;
    for c in raw.chars().filter_map(clean) {
        let width = width(c);
        if used + width > max_width {
            out.truncate(room_for_ellipsis);
            if max_width > 0 {
                out.push(ELLIPSIS);
            }
            return out;
        }
        out.push(c);
        used += width;
        if used < max_width {
            room_for_ellipsis = out.len();
        }
    }
    out
}

fn clean(c: char) -> Option<char> {
    if is_format(c) {
        None
    } else if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
        Some(REPLACEMENT)
    } else {
        Some(c)
    }
}

fn is_format(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0000}'..='\u{E007F}')
}

/// Columns a character takes on a terminal: combining marks none, East Asian wide characters
/// and emoji two, the rest one.
fn width(c: char) -> usize {
    match c {
        '\u{0300}'..='\u{036F}'
        | '\u{1AB0}'..='\u{1AFF}'
        | '\u{1DC0}'..='\u{1DFF}'
        | '\u{20D0}'..='\u{20FF}'
        | '\u{FE00}'..='\u{FE0F}'
        | '\u{FE20}'..='\u{FE2F}' => 0,
        '\u{1100}'..='\u{115F}'
        | '\u{2E80}'..='\u{A4CF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FE30}'..='\u{FE6F}'
        | '\u{FF00}'..='\u{FF60}'
        | '\u{FFE0}'..='\u{FFE6}'
        | '\u{1F300}'..='\u{1F64F}'
        | '\u{1F900}'..='\u{1F9FF}'
        | '\u{20000}'..='\u{3FFFD}' => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests;
