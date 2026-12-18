//! Installing a package file: its path is typed, what it is and what it would bring are shown,
//! and a `y` installs it. If nothing signs it, that is said and it takes `y` and then `Enter`:
//! its scripts run as root, so installing it gives root to whoever made it.

use std::path::PathBuf;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Details, Error, PackageId, file_command};

use super::{PackagesPanel, Stage};
use crate::{
    act::{Act, PackageFile},
    file::{self, Problem},
    job::Request,
};

const MAX_TYPED: usize = 1024;

/// The path being typed, and what is wrong with it.
#[derive(Default)]
pub struct FileBox {
    pub(crate) typed: String,
    pub(crate) problem: Option<Problem>,
}

impl PackagesPanel {
    pub(super) fn open_file_box(&mut self) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if self.daemon.is_some() {
            self.file_box = Some(FileBox::default());
        }
    }

    pub(super) fn type_in_file_box(&mut self, code: KeyCode) {
        let (Some(typing), Some(daemon)) = (&mut self.file_box, &self.daemon) else {
            return;
        };
        // What was wrong is of what was there: it goes as soon as that changes.
        if matches!(code, KeyCode::Backspace | KeyCode::Char(_)) {
            typing.problem = None;
        }
        let pacman = daemon.whole_upgrades_only();
        match code {
            KeyCode::Esc => self.file_box = None,
            KeyCode::Backspace => {
                typing.typed.pop();
            }
            KeyCode::Char(c) if !c.is_control() && typing.typed.len() < MAX_TYPED => {
                typing.typed.push(c);
            }
            KeyCode::Enter => {
                let home = std::env::var_os("HOME").map(PathBuf::from);
                match file::check(&typing.typed, home.as_deref(), daemon, &self.trust) {
                    // PackageKit cannot read a file for pacman: the user installs it.
                    Ok((path, _)) if pacman => self.hand_over_file(&path),
                    Ok((path, pin)) => {
                        if self.send(Request::File(path.clone())) {
                            self.file_box = None;
                            self.file_pin = Some(pin);
                            self.stage = Stage::ReadingFile(path);
                        }
                    }
                    Err(problem) => typing.problem = Some(problem),
                }
            }
            _ => {}
        }
    }

    fn hand_over_file(&mut self, path: &str) {
        self.file_box = None;
        match file_command(path) {
            Some(command) => self.stage = Stage::ByHand(command),
            None => self.notice = Some((t!("by_hand_unsafe").into_owned(), false)),
        }
    }

    /// What the file says it is: then what installing it would do is simulated.
    pub(super) fn take_file(
        &mut self,
        path: String,
        result: Result<(Option<PackageId>, Details), Error>,
    ) {
        if !matches!(&self.stage, Stage::ReadingFile(asked) if *asked == path) {
            return;
        }
        self.stage = Stage::Idle;
        let pin = self.file_pin.take();
        let (id, details) = match result {
            Ok(said) => said,
            Err(error) => {
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
                return;
            }
        };
        let Some(pin) = pin else {
            return;
        };
        self.start(Act::File(PackageFile::new(
            path,
            id.as_ref(),
            &details,
            pin,
        )));
    }

    /// Nothing signs the file: asks again, by name, whether to install it all the same.
    pub(super) fn ask_untrusted(&mut self, file: PackageFile) {
        self.activity = None;
        self.stage = Stage::Untrusted(file, String::new());
    }

    pub(super) fn type_in_untrusted(&mut self, code: KeyCode) {
        let Stage::Untrusted(file, typed) = &mut self.stage else {
            return;
        };
        match code {
            KeyCode::Backspace => {
                typed.pop();
            }
            KeyCode::Char(c) if typed.is_empty() => typed.push(c),
            KeyCode::Enter if typed.eq_ignore_ascii_case("y") => {
                let act = Act::File(PackageFile {
                    trusted: false,
                    ..file.clone()
                });
                self.stage = Stage::Idle;
                self.make(act);
            }
            KeyCode::Enter | KeyCode::Esc => self.stage = Stage::Idle,
            _ => {}
        }
    }
}

impl PackagesPanel {
    /// A file handed over by another panel: the same as typing its path, once PackageKit has
    /// said what it is.
    pub(super) fn install_pending(&mut self) {
        if self.daemon.is_none() {
            return;
        }
        let Some(path) = self.pending_file.take() else {
            return;
        };
        if self.stage != Stage::Idle || self.activity.is_some() {
            self.notice = Some((t!("busy").into_owned(), false));
            return;
        }
        (self.open, self.repos, self.typing, self.picker) = (None, None, None, None);
        self.open_file_box();
        if let Some(typing) = &mut self.file_box {
            typing.typed = path;
            self.type_in_file_box(KeyCode::Enter);
        }
    }
}
