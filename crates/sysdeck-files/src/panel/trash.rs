//! The trash: open it, see where things came from, put them back and empty it.

use rust_i18n::t;
use sysdeck_panel::LineForm;

use super::{FilesPanel, Typing, work::Confirm};
use crate::ops::Operation;

impl FilesPanel {
    /// Whether the folder shown is the one where the trash keeps what it holds.
    pub(crate) fn in_trash(&self) -> bool {
        self.disk
            .trash_folder()
            .is_some_and(|trash| trash == self.folder)
    }

    pub(super) fn open_trash(&mut self) {
        match self.disk.trash_folder() {
            Some(folder) => self.enter(folder),
            None => self.notice = Some(t!("no_trash").into_owned()),
        }
    }

    /// Puts the marked entries, or the one under the cursor, back where they came from.
    pub(super) fn restore(&mut self) {
        if !self.in_trash() {
            self.notice = Some(t!("only_in_trash").into_owned());
            return;
        }
        if let Some(names) = self.targets() {
            self.begin(Operation::Restore { names }, None);
        }
    }

    /// Asks to type the word before deleting everything in the trash for good.
    pub(super) fn ask_empty(&mut self) {
        if !self.in_trash() {
            self.notice = Some(t!("only_in_trash").into_owned());
            return;
        }
        let question = t!("empty_question", word = t!("confirm_word")).into_owned();
        let form = LineForm::new(t!("empty_title"), question.clone());
        self.work.confirm = Some(Confirm {
            operation: Operation::Empty,
            question,
        });
        self.typing = Some((Typing::Delete, form));
    }

    /// The keys that would take things out of the trash without their record, or put
    /// something in it by hand, are refused there; says so and returns `true`.
    pub(super) fn refuse_in_trash(&mut self) -> bool {
        let refused = self.in_trash();
        if refused {
            self.notice = Some(t!("not_in_trash").into_owned());
        }
        refused
    }
}
