//! `/proc/self/mountinfo`: where each device is mounted, in the namespace of the caller. Read
//! with a cap; a line that does not parse is skipped.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 4 << 20;
/// The table of the process itself: the namespace the sweep and the run mount in.
pub const MOUNTINFO: &str = "/proc/self/mountinfo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub at: PathBuf,
    pub source: String,
}

pub fn read_mountinfo(path: &Path) -> Option<Vec<Mount>> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    Some(parse_mountinfo(&text))
}

/// `36 35 98:0 /root /mnt rw,x master:1 - ext4 /dev/mapper/vg-lv rw`: the mount point is the
/// fifth field, the source the second one after the dash. Spaces in a path are `\040`.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Mount> {
    let (head, tail) = line.split_once(" - ")?;
    let at = head.split(' ').nth(4)?;
    let source = tail.split(' ').nth(1)?;
    Some(Mount {
        at: PathBuf::from(unescape(at)?),
        source: unescape(source)?,
    })
}

/// `\ooo` is a byte in octal; any other backslash is not what the kernel writes.
fn unescape(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        if *first == b'\\' {
            let (digits, tail) = after.split_first_chunk::<3>()?;
            out.push(octal(digits)?);
            rest = tail;
        } else {
            out.push(*first);
            rest = after;
        }
    }
    String::from_utf8(out).ok()
}

/// The byte that three octal digits write: none if one is not a digit or the number is not a byte.
fn octal(digits: &[u8; 3]) -> Option<u8> {
    digits.iter().try_fold(0u8, |sum, digit| {
        let digit = u8::try_from(char::from(*digit).to_digit(8)?).ok()?;
        sum.checked_mul(8)?.checked_add(digit)
    })
}
