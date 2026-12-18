//! The questions of the operations: what is asked of the user, and what is typed back.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::LineForm;

use super::{Confirm, FilesPanel, Typing};
use crate::{
    model::Entry,
    ops::{MAX_TARGETS, NameProblem, Operation, Pinned, check_name},
};

impl FilesPanel {
    pub(in crate::panel) fn ask_new(&mut self) {
        let form = LineForm::new(t!("new_title"), t!("new_question"));
        self.typing = Some((Typing::Create, form));
    }

    pub(in crate::panel) fn ask_rename(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if !entry.exact {
            self.notice = Some(t!("inexact").into_owned());
            return;
        }
        let name = entry.name.clone();
        let form =
            LineForm::new(t!("rename_title"), t!("rename_question", name = name)).prefilled(&name);
        self.work.renaming = Some(name);
        self.typing = Some((Typing::Rename, form));
    }

    /// Asks for a yes before sending the targets to the trash.
    pub(in crate::panel) fn ask_trash(&mut self) {
        let Some(names) = self.targets() else {
            return;
        };
        let question = if let [name] = names.as_slice() {
            t!("trash_one", name = name).into_owned()
        } else {
            t!("trash_many", count = names.len()).into_owned()
        };
        let folder = self.folder.clone();
        let targets = self.pinned(&names);
        let operation = Operation::Trash { folder, targets };
        self.work.confirm = Some(Confirm {
            operation,
            question,
        });
    }

    /// Asks to type a word before deleting for good: a key press is too easy to give.
    pub(in crate::panel) fn ask_delete(&mut self) {
        let Some(names) = self.targets() else {
            return;
        };
        let question = if let [name] = names.as_slice() {
            t!("delete_one", name = name, word = t!("confirm_word")).into_owned()
        } else {
            t!(
                "delete_many",
                count = names.len(),
                word = t!("confirm_word")
            )
            .into_owned()
        };
        let folder = self.folder.clone();
        let form = LineForm::new(t!("delete_title"), question.clone());
        let targets = self.pinned(&names);
        self.work.confirm = Some(Confirm {
            operation: Operation::Remove { folder, targets },
            question,
        });
        self.typing = Some((Typing::Delete, form));
    }

    /// A key while the box that asks for a yes is open: only `y` says yes.
    pub(in crate::panel) fn confirm_key(&mut self, code: KeyCode) {
        let Some(confirm) = self.work.confirm.take() else {
            return;
        };
        if code == KeyCode::Char('y') {
            self.begin(confirm.operation, None);
        }
    }

    pub(in crate::panel) fn created(&mut self, text: &str) {
        let name = text.trim_end_matches('/').to_owned();
        if !self.name_fits(&name) {
            return;
        }
        let operation = Operation::Create {
            folder: self.folder.clone(),
            is_folder: text.ends_with('/'),
            name: name.clone(),
        };
        self.begin(operation, Some(name));
    }

    pub(in crate::panel) fn renamed(&mut self, text: &str) {
        let Some(from) = self.work.renaming.take() else {
            return;
        };
        if text == from || !self.name_fits(text) {
            return;
        }
        let operation = Operation::Rename {
            folder: self.folder.clone(),
            from,
            to: text.to_owned(),
        };
        self.begin(operation, Some(text.to_owned()));
    }

    /// The word was typed: delete, if it is the right one.
    pub(in crate::panel) fn deleted(&mut self, text: &str) {
        let Some(confirm) = self.work.confirm.take() else {
            return;
        };
        if text.to_lowercase() == t!("confirm_word").to_lowercase() {
            self.begin(confirm.operation, None);
        } else {
            self.notice = Some(t!("not_confirmed").into_owned());
        }
    }

    /// The line was given up: what was waiting for it goes too.
    pub(in crate::panel) fn drop_waiting(&mut self) {
        self.work.confirm = None;
        self.work.renaming = None;
    }

    /// The marked entries, or the one under the cursor, if they can be operated on.
    pub(in crate::panel) fn targets(&mut self) -> Option<Vec<String>> {
        match self.chosen() {
            Ok(names) => Some(names),
            Err(reason) => {
                self.notice = Some(t!(reason).into_owned());
                None
            }
        }
    }

    /// The chosen names with what they are in the listing now, which is what the user is
    /// looking at when saying yes: it is checked again when the operation runs.
    fn pinned(&self, names: &[String]) -> Vec<Pinned> {
        let listing = self.listing();
        let pin_of = |name: &String| {
            listing
                .and_then(|l| l.entries.iter().find(|e| e.name == *name))
                .and_then(|e| e.pin)
        };
        names
            .iter()
            .map(|name| Pinned {
                name: name.clone(),
                pin: pin_of(name),
            })
            .collect()
    }

    pub(in crate::panel) fn chosen(&self) -> Result<Vec<String>, &'static str> {
        let listing = self.listing().ok_or("nothing_here")?;
        let marked = &self.work.marks;
        let entries: Vec<&Entry> = if marked.is_empty() {
            self.current().into_iter().collect()
        } else {
            listing
                .entries
                .iter()
                .filter(|e| marked.contains(&e.name))
                .collect()
        };
        if entries.is_empty() {
            Err("nothing_here")
        } else if entries.len() > MAX_TARGETS {
            Err("too_many")
        } else if entries.iter().any(|e| !e.exact) {
            Err("inexact")
        } else {
            Ok(entries.iter().map(|e| e.name.clone()).collect())
        }
    }

    /// Whether `name` can be given to something new here, saying why not if it cannot.
    fn name_fits(&mut self, name: &str) -> bool {
        if let Err(problem) = check_name(name) {
            self.notice = Some(problem_text(problem));
            return false;
        }
        let taken = self
            .listing()
            .is_some_and(|l| l.entries.iter().any(|e| e.name == name));
        if taken {
            self.notice = Some(t!("name_taken", name = name).into_owned());
        }
        !taken
    }
}

fn problem_text(problem: NameProblem) -> String {
    match problem {
        NameProblem::Empty => t!("name_empty"),
        NameProblem::Reserved => t!("name_reserved"),
        NameProblem::NotOneStep => t!("name_not_one_step"),
        NameProblem::ControlCharacter => t!("name_control"),
        NameProblem::TooLong => t!("name_too_long"),
    }
    .into_owned()
}
