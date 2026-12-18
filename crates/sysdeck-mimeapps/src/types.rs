//! The MIME database of `shared-mime-info`: `mime/types`, `mime/globs2` and `mime/<type>.xml`.

use std::collections::BTreeMap;

use crate::dirs::Dirs;
use crate::keyfile::{Line, classify};
use crate::limits::{MAX_GLOBS, MAX_LIST_FILE, MAX_SMALL_FILE, MAX_TEXT, MAX_TYPES};
use crate::names::valid_mime_type;
use crate::textfile::read_text_lenient;

/// A MIME type the system knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MimeType {
    /// `text/html`.
    pub name: String,
    /// The glob patterns of its files (`*.html`), at most 64.
    pub globs: Vec<String>,
}

const MAX_GLOB: usize = 128;

/// Every type of `mime/types` and `mime/globs2` of the data folders, by name. Lines that are
/// not valid are skipped, and there are at most 20 000 types.
pub(crate) fn read_types(dirs: &Dirs) -> BTreeMap<String, MimeType> {
    let mut found = BTreeMap::new();
    for root in dirs.data_roots() {
        if let Some(text) = read_text_lenient(&root.join("mime/types"), MAX_LIST_FILE) {
            for line in text.lines() {
                add(&mut found, line.trim(), None);
            }
        }
        if let Some(text) = read_text_lenient(&root.join("mime/globs2"), MAX_LIST_FILE) {
            for line in text.lines().filter(|l| classify(l) != Line::Comment) {
                let mut fields = line.splitn(3, ':').skip(1);
                if let (Some(name), Some(rest)) = (fields.next(), fields.next()) {
                    add(&mut found, name, rest.split(':').next());
                }
            }
        }
    }
    found
}

pub(crate) fn add(found: &mut BTreeMap<String, MimeType>, name: &str, glob: Option<&str>) {
    if !valid_mime_type(name) {
        return;
    }
    if !found.contains_key(name) && found.len() >= MAX_TYPES {
        return;
    }
    let entry = found.entry(name.to_owned()).or_insert_with(|| MimeType {
        name: name.to_owned(),
        globs: Vec::new(),
    });
    let Some(glob) = glob.filter(|g| valid_glob(g)) else {
        return;
    };
    if entry.globs.len() < MAX_GLOBS && !entry.globs.iter().any(|known| known == glob) {
        entry.globs.push(glob.to_owned());
    }
}

fn valid_glob(glob: &str) -> bool {
    !glob.is_empty() && glob.len() <= MAX_GLOB && !glob.chars().any(char::is_control)
}

/// The English description of a type (`HTML document`), from `mime/<type>.xml`; `None` if the
/// type is not valid or has none.
pub fn description(dirs: &Dirs, mime: &str) -> Option<String> {
    if !valid_mime_type(mime) {
        return None;
    }
    dirs.data_roots().find_map(|root| {
        let file = root.join("mime").join(format!("{mime}.xml"));
        let text = read_text_lenient(&file, MAX_SMALL_FILE)?;
        comment(&text)
    })
}

/// The text of the first `<comment>` that has no `xml:lang`.
fn comment(xml: &str) -> Option<String> {
    let start = xml.find("<comment>")? + "<comment>".len();
    let end = start + xml[start..].find("</comment>")?;
    let text = unescape(xml[start..end].trim());
    let text: String = text.chars().take(MAX_TEXT).collect();
    (!text.is_empty() && !text.chars().any(char::is_control)).then_some(text)
}

fn unescape(text: &str) -> String {
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text.to_owned(), |text, (entity, plain)| {
        text.replace(entity, plain)
    })
}

#[cfg(test)]
mod tests;
