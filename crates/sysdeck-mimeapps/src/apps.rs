//! The desktop entries of `applications/`, read for what decides whether an app opens a type.
//! `Exec` and the rest are never read.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use crate::dirs::Dirs;
use crate::keyfile::{items, pairs};
use crate::limits::{MAX_APPS, MAX_DEPTH, MAX_SMALL_FILE, MAX_TEXT, MAX_TYPES_PER_APP};
use crate::names::{valid_desktop_id, valid_mime_type};
use crate::textfile::read_text_lenient;

/// An installed application, as far as MIME types go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The desktop file id: `org.gnome.Nautilus.desktop`.
    pub id: String,
    /// `Name=`, or the id without `.desktop` if it has none.
    pub name: String,
    /// `NoDisplay=true`: it is not for menus, but it may still open a type.
    pub no_display: bool,
    /// `MimeType=`: the types it says it opens, at most 1 024.
    pub mime_types: Vec<String>,
}

/// The apps of `$XDG_DATA_HOME/applications` and `$XDG_DATA_DIRS`; the first folder that has
/// an id wins, also when its entry is `Hidden` (which hides the id altogether).
pub(crate) fn read_apps(dirs: &Dirs) -> BTreeMap<String, App> {
    let mut walk = Walk {
        apps: BTreeMap::new(),
        seen: HashSet::new(),
        budget: MAX_APPS,
    };
    for root in dirs.data_roots() {
        walk.folder(&root.join("applications"), "", 0);
    }
    walk.apps
}

struct Walk {
    apps: BTreeMap<String, App>,
    seen: HashSet<String>,
    /// Entries of folders still to be looked at, so that a huge folder cannot take long.
    budget: usize,
}

impl Walk {
    fn folder(&mut self, folder: &Path, prefix: &str, depth: usize) {
        let Ok(read) = fs::read_dir(folder) else {
            return;
        };
        let mut names: Vec<String> = read
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .take(self.budget)
            .collect();
        self.budget -= names.len();
        names.sort();
        for name in names {
            let path = folder.join(&name);
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            if meta.is_dir() && depth < MAX_DEPTH {
                self.folder(&path, &format!("{prefix}{name}-"), depth + 1);
            } else if meta.is_file() {
                self.file(&path, format!("{prefix}{name}"));
            }
        }
    }

    fn file(&mut self, path: &Path, id: String) {
        if !valid_desktop_id(&id) || !self.seen.insert(id.clone()) {
            return;
        }
        let Some(text) = read_text_lenient(path, MAX_SMALL_FILE) else {
            return;
        };
        if let Some(app) = parse(&id, &text) {
            self.apps.insert(id, app);
        }
    }
}

/// `None` for what is hidden or is not an application.
fn parse(id: &str, text: &str) -> Option<App> {
    let entry = pairs(text, "Desktop Entry");
    let get = |key: &str| entry.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    if get("Hidden") == Some("true") || get("Type").is_some_and(|kind| kind != "Application") {
        return None;
    }
    let name = get("Name")
        .map(clean)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| id.trim_end_matches(".desktop").to_owned());
    let mime_types = get("MimeType")
        .into_iter()
        .flat_map(items)
        .filter(|mime| valid_mime_type(mime))
        .take(MAX_TYPES_PER_APP)
        .map(str::to_owned)
        .collect();
    Some(App {
        id: id.to_owned(),
        name,
        no_display: get("NoDisplay") == Some("true"),
        mime_types,
    })
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}

#[cfg(test)]
mod tests;
