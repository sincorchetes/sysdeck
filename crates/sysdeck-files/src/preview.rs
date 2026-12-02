//! What a file looks like in the column on the right: its first lines if it is text. A file
//! comes from anywhere, so what is shown is bounded and cleaned: nothing in it can move the
//! cursor, change the title or start an escape sequence of the terminal.

/// Most bytes read of a file to show.
pub const MAX_BYTES: usize = 16 * 1024;
/// Most lines shown.
pub const MAX_LINES: usize = 200;
/// Longest line shown, in characters.
pub const MAX_WIDTH: usize = 240;
/// Spaces a tab is shown as.
const TAB: &str = "    ";

/// The first lines of `bytes` if they are text, and whether there was more than is shown.
/// A NUL byte, or something that is not UTF-8 in the middle, says it is not text; a
/// character cut at the end of what was read is not a reason.
pub fn text(bytes: &[u8], file_has_more: bool) -> Option<(Vec<String>, bool)> {
    if bytes.contains(&0) {
        return None;
    }
    let valid = match std::str::from_utf8(bytes) {
        Ok(all) => all,
        Err(error) if error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    let mut lines: Vec<String> = valid.lines().take(MAX_LINES + 1).map(clean_line).collect();
    let more = file_has_more || lines.len() > MAX_LINES;
    lines.truncate(MAX_LINES);
    Some((lines, more))
}

/// A line with tabs as spaces, every other control character replaced and the width bounded.
fn clean_line(line: &str) -> String {
    let mut shown = String::new();
    for c in line.chars() {
        if shown.chars().count() >= MAX_WIDTH {
            break;
        }
        match c {
            '\t' => shown.push_str(TAB),
            c if c.is_control() => shown.push('\u{fffd}'),
            c => shown.push(c),
        }
    }
    shown.chars().take(MAX_WIDTH).collect()
}

#[cfg(test)]
mod tests;
