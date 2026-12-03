//! One package, open: what it is, its versions, and what can be asked about each.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Change, Error, Package, PackageId};
use sysdeck_panel::Scroll;

use super::{PackagesPanel, installed};
use crate::{act::Act, job::Request, source::About};

pub struct Open {
    pub(crate) package: Package,
    /// `None` until PackageKit answers.
    pub(crate) about: Option<Result<About, String>>,
    /// The version the cursor is on.
    pub(crate) cursor: usize,
    pub(crate) scroll: Scroll,
}

impl Open {
    /// Every version known, or at least the one that was opened.
    pub(crate) fn versions(&self) -> Vec<&Package> {
        match &self.about {
            Some(Ok(about)) if !about.versions.is_empty() => about.versions.iter().collect(),
            _ => vec![&self.package],
        }
    }

    fn current(&self) -> Option<&Package> {
        self.versions().get(self.cursor).copied()
    }

    /// Whether some version of it is installed for the architecture of `package`.
    fn has_installed(&self, package: &Package) -> bool {
        self.versions()
            .iter()
            .any(|v| installed(v) && v.id.arch() == package.id.arch())
    }
}

impl PackagesPanel {
    pub(super) fn open_current(&mut self) {
        let Some(package) = self.visible().get(self.selected).cloned() else {
            return;
        };
        if self.send(Request::About(package.id.clone())) {
            self.open = Some(Open {
                package,
                about: None,
                cursor: 0,
                scroll: Scroll::default(),
            });
        }
    }

    pub(super) fn type_in_open(&mut self, code: KeyCode) {
        let Some(open) = &mut self.open else {
            return;
        };
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('q' | 'h') => self.open = None,
            KeyCode::Down | KeyCode::Char('j') => {
                open.cursor = (open.cursor + 1).min(open.versions().len() - 1);
            }
            KeyCode::Up | KeyCode::Char('k') => open.cursor = open.cursor.saturating_sub(1),
            KeyCode::PageDown | KeyCode::PageUp => {
                open.scroll.handle_key(code);
            }
            KeyCode::Char('i') => self.ask_to_install(),
            KeyCode::Char('x') => self.ask_to_remove(),
            _ => {}
        }
    }

    fn ask_to_install(&mut self) {
        let Some((open, version)) = self.open.as_ref().and_then(|o| Some((o, o.current()?))) else {
            return;
        };
        if installed(version) {
            self.notice = Some((t!("already_installed").into_owned(), false));
            return;
        }
        let ids = vec![version.id.clone()];
        // With another version installed this one takes its place, newer or older.
        let change = if open.has_installed(version) {
            Change::Replace(ids)
        } else {
            Change::Install(ids)
        };
        self.start(Act::Packages(change));
    }

    fn ask_to_remove(&mut self) {
        let Some(version) = self.open.as_ref().and_then(Open::current) else {
            return;
        };
        if !installed(version) {
            self.notice = Some((t!("not_installed").into_owned(), false));
            return;
        }
        self.start(Act::Packages(Change::Remove(vec![version.id.clone()])));
    }

    pub(super) fn take_about(&mut self, id: &PackageId, result: Result<About, Error>) {
        if let Some(open) = &mut self.open
            && open.package.id == *id
        {
            open.about = Some(result.map_err(|e| e.to_string()));
            open.cursor = open.cursor.min(open.versions().len() - 1);
        }
    }
}
