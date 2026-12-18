//! What the panel knows about files: the entries of a folder, what a preview holds, and the
//! ways to sort.

use std::{path::PathBuf, time::Duration};

use crate::ops::Pin;

/// Most entries kept of one folder. A folder can have millions, and each costs memory and a
/// line on screen, so the rest are left out and the listing says so.
pub const MAX_ENTRIES: usize = 5000;
/// Longest name kept, in characters (Linux allows 255 bytes).
pub const MAX_NAME: usize = 255;

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    /// A link, and where it leads: to a folder (which can be entered), to something else, or
    /// to nothing.
    Symlink(Target),
    /// A socket, a pipe or a device: never opened, because opening some of them waits for
    /// ever.
    Other,
}

/// Where a link leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Dir,
    File,
    Broken,
}
/// What the trash remembers of something it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The path it had, cleaned to be shown.
    pub path: String,
    /// When it was deleted, as the record says.
    pub deleted: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name, cleaned: it comes from whoever made the file.
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// How long ago it was changed, when the system says.
    pub age: Option<Duration>,
    /// The permission bits, as `chmod` writes them.
    pub mode: u32,
    /// Whether `name` is exactly what the file is called: nothing was replaced or cut.
    /// Only such an entry can be operated on, so a cleaned name never reaches another file.
    pub exact: bool,
    /// Where it came from and when it was deleted, for what is in the trash.
    pub origin: Option<Origin>,
    /// What it was when it was listed, so that what is confirmed is what is changed. A listing
    /// that is not of a disk has none.
    pub pin: Option<Pin>,
}

impl Entry {
    /// Whether it starts with a dot, which is how a file is hidden.
    pub fn hidden(&self) -> bool {
        self.name.starts_with('.')
    }

    /// Whether it is, or leads to, a folder: what can be entered and listed.
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, Kind::Dir | Kind::Symlink(Target::Dir))
    }
}

/// The contents of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// There were more than [`MAX_ENTRIES`], and the rest were left out.
    pub truncated: bool,
}

/// What the column on the right shows for the entry under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    Nothing,
    /// The contents of a folder.
    Folder(Listing),
    /// The first lines of a text file, and whether there was more.
    Text {
        lines: Vec<String>,
        more: bool,
    },
    /// A file that is not text.
    Binary(u64),
    /// Something that is not opened: a socket, a pipe, a device.
    Special,
    /// A link that leads nowhere.
    Broken,
}

/// How a folder is ordered. Folders always come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    Size,
    /// Newest first.
    Modified,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Name => Self::Size,
            Self::Size => Self::Modified,
            Self::Modified => Self::Name,
        }
    }
}

/// Puts the folders first and the rest in the order asked for.
pub fn sort(entries: &mut [Entry], by: Sort) {
    entries.sort_by(|a, b| {
        let folders = b.is_folder().cmp(&a.is_folder());
        folders
            .then_with(|| match by {
                Sort::Name => std::cmp::Ordering::Equal,
                Sort::Size => b.size.cmp(&a.size),
                Sort::Modified => a.age.cmp(&b.age),
            })
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// A name that is safe to show: control characters (which could move the cursor or start an
/// escape sequence) are replaced and the length is bounded.
pub fn clean(raw: &str) -> String {
    raw.chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// `rwxr-xr-x`: the permission bits as `ls -l` shows them.
pub fn mode_text(mode: u32) -> String {
    "rwxrwxrwx"
        .chars()
        .enumerate()
        .map(|(at, letter)| {
            if mode & (0o400 >> at) != 0 {
                letter
            } else {
                '-'
            }
        })
        .collect()
}

/// How long ago, in the biggest unit that is whole: `5s`, `3m`, `2h`, `4d`, `7w`, `3mo`, `2y`.
pub fn age_text(age: Duration) -> String {
    let secs = age.as_secs();
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        86_400..604_800 => format!("{}d", secs / 86_400),
        604_800..2_592_000 => format!("{}w", secs / 604_800),
        2_592_000..31_536_000 => format!("{}mo", secs / 2_592_000),
        _ => format!("{}y", secs / 31_536_000),
    }
}

/// Where the panel starts: the home folder, or the root when there is none that is absolute.
pub fn start_folder() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

#[cfg(test)]
mod tests;
