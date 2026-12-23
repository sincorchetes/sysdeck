//! Showing a path that another panel found: its folder, with the cursor on it.

use std::path::{Component, Path, PathBuf};

use rust_i18n::t;
use sysdeck_panel::PanelView;

use super::FilesPanel;

impl FilesPanel {
    /// Goes to the folder of `path` with the cursor on it, and says whether it did. A path that
    /// is not absolute, or that has `.` or `..` in it, is refused, and so is any request while a
    /// line, a dialog or a question is open: what was being done is not lost to it. The path is
    /// not followed if it is a link, and a folder is selected in the one above it, not entered.
    pub(super) fn reveal_path(&mut self, path: &Path) -> bool {
        let Some((folder, name)) = split(path) else {
            return false;
        };
        if self.captures_text() {
            return false;
        }
        if name.starts_with('.') && !self.show_hidden {
            self.show_hidden = true;
            self.notice = Some(t!("hidden_shown").into_owned());
        }
        self.filter.clear();
        // On a panel that was never shown the request waits for the job, and showing it enters
        // the same folder again with the cursor kept.
        self.enter(folder.to_path_buf());
        self.selected = Some(name.to_owned());
        true
    }
}

/// The folder and the name of a path that is absolute and written in full, with no `.`, no `..`,
/// no empty part and no slash at the end: every path but the root.
fn split(path: &Path) -> Option<(&Path, &str)> {
    let plain = path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    // Walking the parts and putting them together again drops `.` and doubled or last slashes.
    let rebuilt: PathBuf = path.components().collect();
    if !(plain && rebuilt.as_os_str() == path.as_os_str()) {
        return None;
    }
    Some((path.parent()?, path.file_name()?.to_str()?))
}

#[cfg(test)]
mod tests;
