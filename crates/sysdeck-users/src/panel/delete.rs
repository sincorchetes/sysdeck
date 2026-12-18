//! Deleting a user or a group made here: the name has to be typed, and the person running sysdeck
//! or a system/privileged group is never offered.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::group_file::{GID_MIN, is_powerful};
use sysdeck_panel::{LineForm, LineOutcome};

use super::{DeleteTarget, Deleting, Row, UsersPanel};
use crate::{accounts::Action, model::FIRST_PERSON};

impl UsersPanel {
    /// Asks to delete the user or the group under the cursor. With `remove_files` a user's home
    /// folder and mail go too.
    pub(super) fn ask_delete(&mut self, remove_files: bool) {
        match self.current() {
            Some(Row::User(_)) => self.ask_delete_user(remove_files),
            Some(Row::Group(_)) => self.ask_delete_group(remove_files),
            None => {}
        }
    }

    fn ask_delete_user(&mut self, remove_files: bool) {
        let Some(user) = self.current_user() else {
            return;
        };
        if self.declarative {
            let name = user.name.clone();
            self.notice = Some((t!("delete_on_nixos", name = name).into_owned(), false));
            return;
        }
        let me = self.snapshot.as_ref().map_or(u32::MAX, |s| s.me);
        if user.uid == me {
            self.notice = Some((t!("delete_yourself").into_owned(), false));
            return;
        }
        if user.uid < FIRST_PERSON {
            return;
        }
        let key = if remove_files {
            "delete_question_files"
        } else {
            "delete_question"
        };
        let form = LineForm::new(
            t!("delete_title"),
            t!(key, name = user.name, home = user.home),
        );
        self.deleting = Some(Deleting {
            target: DeleteTarget::User {
                uid: user.uid,
                home: user.home.clone(),
                remove_files,
            },
            name: user.name.clone(),
            form,
        });
    }

    fn ask_delete_group(&mut self, remove_files: bool) {
        if remove_files {
            self.notice = Some((t!("delete_files_only_users").into_owned(), false));
            return;
        }
        let (Some(snapshot), Some(group)) = (self.snapshot.as_ref(), self.current_group()) else {
            return;
        };
        if group.gid < GID_MIN || is_powerful(&group.name) {
            self.notice = Some((t!("delete_system_group").into_owned(), false));
            return;
        }
        if !snapshot.primary_of(group).is_empty() {
            let name = group.name.clone();
            self.notice = Some((t!("delete_group_in_use", name = name).into_owned(), false));
            return;
        }
        if self.declarative {
            let name = group.name.clone();
            self.notice = Some((t!("delete_group_on_nixos", name = name).into_owned(), false));
            return;
        }
        let name = group.name.clone();
        let form = LineForm::new(
            t!("delete_group_title"),
            t!("delete_group_question", name = name),
        );
        self.deleting = Some(Deleting {
            target: DeleteTarget::Group,
            name,
            form,
        });
    }

    pub(super) fn delete_key(&mut self, code: KeyCode) {
        let Some(deleting) = self.deleting.as_mut() else {
            return;
        };
        match deleting.form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.deleting = None,
            LineOutcome::Submit(typed) => {
                let Some(deleting) = self.deleting.take() else {
                    return;
                };
                if typed.trim() != deleting.name {
                    self.notice = Some((t!("delete_not_typed").into_owned(), false));
                    return;
                }
                let action = match deleting.target {
                    DeleteTarget::User {
                        uid,
                        home,
                        remove_files,
                    } => Action::Delete {
                        uid,
                        name: deleting.name,
                        home,
                        remove_files,
                    },
                    DeleteTarget::Group => Action::DeleteGroup {
                        name: deleting.name,
                    },
                };
                self.send(action);
            }
        }
    }
}
