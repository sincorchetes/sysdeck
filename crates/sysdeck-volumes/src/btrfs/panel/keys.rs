//! What each key does in the tab, depending on the line the cursor is on.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{
    BtrfsPanel,
    forms::{Form, Outcome},
};
use crate::{
    btrfs::{
        model::{Fs, Row, Subvolume},
        storage::{Action, FsGuard, SubvolumePin, Trouble},
    },
    candidates::offered,
    confirm::{Answer, Confirm},
};

/// What a trouble says, in the words of the user.
pub fn words(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("no_udisks").into_owned(),
        Trouble::Other(text) => text.clone(),
    }
}

/// What the cursor is on, copied so that the panel can be changed.
enum Target {
    Fs(Fs),
    Subvolume(Fs, Subvolume),
}

fn guard(fs: &Fs) -> FsGuard {
    FsGuard {
        uuid: fs.uuid.clone(),
    }
}

impl BtrfsPanel {
    pub(super) fn press(&mut self, code: KeyCode) {
        if self.form.is_some() {
            self.answer_form(code);
            return;
        }
        if self.confirm.is_some() {
            self.answer_confirm(code);
            return;
        }
        self.notice = None;
        self.info = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Char('n') => self.open_new(),
            KeyCode::Char(key) => self.act_on_line(key),
            _ => {}
        }
    }

    fn target(&self) -> Option<Target> {
        let snapshot = self.snapshot()?;
        Some(match self.current()? {
            Row::Fs(f) => Target::Fs(snapshot.filesystems.get(f)?.clone()),
            Row::Subvolume(f, s) => {
                let fs = snapshot.filesystems.get(f)?;
                Target::Subvolume(fs.clone(), fs.subvolumes.get(s)?.clone())
            }
        })
    }

    fn act_on_line(&mut self, key: char) {
        match (self.target(), key) {
            (Some(Target::Fs(fs)), 'a') => self.open_add(&fs),
            (Some(Target::Fs(fs)), 'r') => self.open_remove(&fs),
            (Some(Target::Fs(fs)), 'v') => self.open_subvolume(&fs),
            (Some(Target::Fs(fs)), 'l') if fs.is_mounted() => {
                self.notice = Some(t!("btrfs_label_mounted").into_owned())
            }
            (Some(Target::Fs(fs)), 'l') => {
                self.form = Some(Form::label(&fs.block, guard(&fs), &fs.label))
            }
            (Some(Target::Subvolume(fs, sub)), 'p') => {
                let source = SubvolumePin {
                    id: sub.id,
                    path: sub.path,
                };
                self.form = Some(Form::snapshot(&fs.block, guard(&fs), source));
            }
            (Some(Target::Subvolume(fs, sub)), 'x') => self.ask_remove_subvolume(&fs, &sub),
            _ => {}
        }
    }

    fn answer_form(&mut self, code: KeyCode) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.form = None,
            Outcome::Send(action) => {
                self.form = None;
                self.send(action);
            }
            Outcome::Confirm(confirm) => {
                self.form = None;
                self.confirm = Some(confirm);
            }
        }
    }

    fn answer_confirm(&mut self, code: KeyCode) {
        let Some(confirm) = self.confirm.as_mut() else {
            return;
        };
        match confirm.handle_key(code) {
            Answer::Open => {}
            Answer::Cancelled => self.confirm = None,
            Answer::Wrong => {
                self.confirm = None;
                self.notice = Some(t!("confirm_wrong").into_owned());
            }
            Answer::Send(action) => {
                self.confirm = None;
                self.send(action);
            }
        }
    }

    /// Whether the filesystem is mounted; says so if it is not, since its subvolumes and its
    /// devices are only reached through the mount.
    fn needs_mount(&mut self, fs: &Fs) -> bool {
        if !fs.is_mounted() {
            self.notice = Some(t!("not_mounted").into_owned());
        }
        fs.is_mounted()
    }

    fn open_new(&mut self) {
        let candidates = self
            .snapshot()
            .map(|s| offered(&s.blocks))
            .unwrap_or_default();
        if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::new_filesystem(candidates));
        }
    }

    fn open_add(&mut self, fs: &Fs) {
        if !self.needs_mount(fs) {
            return;
        }
        let candidates = self
            .snapshot()
            .map(|s| offered(&s.blocks))
            .unwrap_or_default();
        if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::add_device(&fs.block, guard(fs), candidates));
        }
    }

    fn open_remove(&mut self, fs: &Fs) {
        if !self.needs_mount(fs) {
            return;
        }
        if fs.members.len() < 2 {
            self.notice = Some(t!("only_device").into_owned());
            return;
        }
        let members = fs
            .members
            .iter()
            .map(|m| (m.block.clone(), m.device.clone()))
            .collect();
        self.form = Some(Form::remove_device(&fs.block, guard(fs), members));
    }

    fn open_subvolume(&mut self, fs: &Fs) {
        if self.needs_mount(fs) {
            self.form = Some(Form::new_subvolume(&fs.block, guard(fs)));
        }
    }

    fn ask_remove_subvolume(&mut self, fs: &Fs, sub: &Subvolume) {
        let question = t!("confirm_remove_subvolume", name = &sub.path);
        let action = Action::RemoveSubvolume {
            fs: fs.block.clone(),
            guard: guard(fs),
            subvolume: SubvolumePin {
                id: sub.id,
                path: sub.path.clone(),
            },
        };
        self.confirm = Some(Confirm::typed(sub.path.clone(), action, &question));
    }
}
