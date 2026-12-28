//! The table of mounts (`/proc/self/mountinfo`) read for one question: is **another Btrfs mounted
//! inside** the subvolume? Its files are not in a snapshot of the subvolume, only an empty folder is.
//! Only mounts of Btrfs are looked at, so a `tmpfs` or a bind mount of a folder of another kind does
//! not stop a copy (a `btrfs` that is inside is the one that is a hole in the copy of a subvolume, as
//! a nested subvolume is).

use super::{MOST_LINES, ParseError, bounded};

pub(crate) struct Mount<'a> {
    pub(crate) root: String,
    pub(crate) at: String,
    pub(crate) options: String,
    pub(crate) fs_type: &'a str,
    pub(crate) source: &'a str,
    /// The file system itself is mounted read-only (the first of its own options), whatever this mount says.
    pub(crate) read_only: bool,
}

/// `\040` and the like: how the table writes a space, a tab, a new line and a backslash.
fn unescape(text: &str) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let escape = after
            .split_first_chunk::<3>()
            .filter(|_| *first == b'\\')
            .and_then(|(digits, tail)| Some((octal(digits)?, tail)));
        if let Some((value, tail)) = escape {
            out.push(u8::try_from(value).unwrap_or(b'?'));
            rest = tail;
        } else {
            out.push(*first);
            rest = after;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The number that three octal digits write, if that is what they are. It may be more than a byte.
fn octal(digits: &[u8; 3]) -> Option<u16> {
    digits.iter().try_fold(0u16, |sum, digit| {
        let digit = u16::try_from(char::from(*digit).to_digit(8)?).ok()?;
        sum.checked_mul(8)?.checked_add(digit)
    })
}

pub(crate) fn mounts(table: &str) -> Result<Vec<Mount<'_>>, ParseError> {
    let mut found = Vec::new();
    for (n, line) in table.lines().enumerate() {
        if n >= MOST_LINES {
            return Err(ParseError::TooMuch);
        }
        // `id parent major:minor root at options [optional…] - type source super-options`
        let (before, after) = line.split_once(" - ").ok_or(ParseError::Malformed)?;
        let head: Vec<&str> = before.split(' ').collect();
        let tail: Vec<&str> = after.split(' ').collect();
        let (Some(root), Some(at), Some(fs_type), Some(source)) =
            (head.get(3), head.get(4), tail.first(), tail.get(1))
        else {
            return Err(ParseError::Malformed);
        };
        found.push(Mount {
            root: unescape(root),
            options: head.get(5).copied().unwrap_or_default().to_owned(),
            at: unescape(at),
            fs_type,
            source,
            read_only: tail
                .get(2)
                .is_some_and(|o| o.split(',').next() == Some("ro")),
        });
    }
    Ok(found)
}

/// How many mounts of Btrfs are inside the places where `subvolume` is mounted on the file system that
/// the mount at `top` is of (found by its source). `subvolume` is the path from the top level, and
/// the top mount itself, and our own mounts under `run_dir`, are not "inside".
///
/// An error if there is no mount at `top`.
pub fn mounts_inside(
    table: &str,
    top: &str,
    subvolume: &str,
    run_dir: &str,
) -> Result<u32, ParseError> {
    bounded(table)?;
    let all = mounts(table)?;
    let source = all
        .iter()
        .find(|m| m.at == top && m.fs_type == "btrfs")
        .map(|m| m.source)
        .ok_or(ParseError::Malformed)?;
    let wanted = format!("/{subvolume}");
    let places: Vec<&str> = all
        .iter()
        .filter(|m| m.fs_type == "btrfs" && m.source == source && m.root == wanted)
        .map(|m| m.at.as_str())
        .collect();
    let under_run_dir = |at: &str| at == run_dir || at.starts_with(&format!("{run_dir}/"));
    let inside = all.iter().filter(|m| {
        m.fs_type == "btrfs"
            && !under_run_dir(&m.at)
            && places.iter().any(|place| {
                m.at.starts_with(place) && m.at.as_bytes().get(place.len()) == Some(&b'/')
            })
    });
    u32::try_from(inside.count()).map_err(|_| ParseError::TooMuch)
}

#[cfg(test)]
mod tests {
    use super::unescape;

    #[test]
    fn the_table_writes_a_space_a_tab_a_new_line_and_a_backslash_in_octal() {
        assert_eq!(unescape("a\\040b"), "a b");
        assert_eq!(unescape("a\\011b"), "a\tb");
        assert_eq!(unescape("a\\012b"), "a\nb");
        assert_eq!(unescape("a\\134b"), "a\\b");
        assert_eq!(unescape("\\040"), " ", "at the end of the text");
        assert_eq!(unescape("\\040\\040"), "  ", "one after the other");
        assert_eq!(unescape("\\101\\102"), "AB", "any three octal digits");
        assert_eq!(
            unescape("\\377"),
            "\u{fffd}",
            "a byte that is not text is not a character"
        );
    }

    #[test]
    fn what_is_not_an_escape_is_left_as_it_is() {
        for text in [
            "plain", "", "\\", "\\0", "\\04", "\\089", "\\x41", "a\\", "\\04x", "\\8",
        ] {
            assert_eq!(unescape(text), text, "{text:?}");
        }
        assert_eq!(unescape("\\0409"), " 9", "only three digits");
    }
}
