//! Deleting a user: the name has to be typed, and the person running sysdeck is never offered.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome};

use super::{Deleting, UsersPanel};
use crate::{accounts::Action, model::FIRST_PERSON};

impl UsersPanel {
    /// Asks which user to delete, for the one under the cursor. With `remove_files` their
    /// folder and mail go too.
    pub(super) fn ask_delete(&mut self, remove_files: bool) {
        let Some(user) = self.current_user() else {
            self.notice = Some((t!("delete_only_users").into_owned(), false));
            return;
        };
        // On a declarative system a user is taken away by taking them out of the configuration.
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
            uid: user.uid,
            name: user.name.clone(),
            remove_files,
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
                if typed.trim() == deleting.name {
                    self.send(Action::Delete {
                        uid: deleting.uid,
                        remove_files: deleting.remove_files,
                    });
                } else {
                    self.notice = Some((t!("delete_not_typed").into_owned(), false));
                }
            }
        }
    }
}
