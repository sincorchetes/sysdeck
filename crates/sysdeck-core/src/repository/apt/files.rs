//! Reading apt's files, which anyone may read: no more than a few, none larger than a list of
//! repositories is, and never through a link.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use super::{Block, blocks};

const MAX_FILE: u64 = 64 * 1024;
const MAX_FILES: usize = 256;
const MAX_ENTRIES: usize = 512;
const MAIN: &str = "sources.list";
const FOLDER: &str = "sources.list.d/";

/// A repository, and the file that has it, named from `/etc/apt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub file: String,
    pub block: Block,
}

/// Whether the file is in the deb822 format, from its name. `None` for a name that is not one
/// of apt's files, which is what keeps a caller from naming any other.
pub fn format_of(file: &str) -> Option<bool> {
    if file == MAIN {
        return Some(false);
    }
    let name = file.strip_prefix(FOLDER)?;
    let plain = !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let (_, extension) = name.rsplit_once('.')?;
    match extension {
        "list" if plain => Some(false),
        "sources" if plain => Some(true),
        _ => None,
    }
}

fn read(path: &Path) -> Option<String> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= MAX_FILE).then_some(text)
}

/// The file `file` of `etc_apt`, with its path, its format and its text.
pub fn find(etc_apt: &Path, file: &str) -> Option<(PathBuf, bool, String)> {
    let deb822 = format_of(file)?;
    let path = etc_apt.join(file);
    let text = read(&path)?;
    Some((path, deb822, text))
}

/// Every repository there is, `sources.list` first and then by the name of the file.
pub fn scan(etc_apt: &Path) -> Vec<Entry> {
    let mut files: Vec<String> = fs::read_dir(etc_apt.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(format!("{FOLDER}{}", e.file_name().to_str()?)))
        .filter(|f| format_of(f).is_some())
        .take(MAX_FILES)
        .collect();
    files.sort();
    files.insert(0, MAIN.to_owned());
    files
        .into_iter()
        .filter_map(|file| {
            let (_, deb822, text) = find(etc_apt, &file)?;
            Some((file, blocks(&text, deb822)))
        })
        .flat_map(|(file, found)| {
            found.into_iter().map(move |block| Entry {
                file: file.clone(),
                block,
            })
        })
        .take(MAX_ENTRIES)
        .collect()
}
