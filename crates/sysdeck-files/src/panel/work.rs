//! Operations on files: marks, copy, cut and paste, new files and folders, renaming, the
//! trash and deleting. Nothing here touches the disk: it asks the job, and shows the answer.

use std::{collections::HashSet, path::PathBuf};

use rust_i18n::t;

mod ask;

use super::{FilesPanel, Typing};
use crate::{
    job::Command,
    ops::{Operation, Report},
};

/// What was copied or cut, waiting for a folder to be pasted in.
pub(crate) struct Register {
    folder: PathBuf,
    names: Vec<String>,
    pub(crate) cut: bool,
}

impl Register {
    pub(crate) fn count(&self) -> usize {
        self.names.len()
    }
}

/// An operation waiting for a yes.
pub(crate) struct Confirm {
    pub(crate) operation: Operation,
    pub(crate) question: String,
}

#[derive(Default)]
pub(crate) struct Work {
    pub(crate) marks: HashSet<String>,
    pub(crate) register: Option<Register>,
    pub(crate) confirm: Option<Confirm>,
    /// The entry being renamed, while its new name is typed.
    renaming: Option<String>,
    /// What is being done now: one thing at a time.
    inflight: Option<Operation>,
    /// Where the cursor goes when it is done.
    after: Option<String>,
    /// What went well, in the line below.
    pub(crate) info: Option<String>,
}

impl Work {
    /// A new key hides what the last one said, unless something is still being done.
    pub(super) fn forget_info(&mut self) {
        if self.inflight.is_none() {
            self.info = None;
        }
    }
}

impl FilesPanel {
    pub(super) fn toggle_mark(&mut self) {
        let Some(name) = self.current().map(|e| e.name.clone()) else {
            return;
        };
        if !self.work.marks.remove(&name) {
            self.work.marks.insert(name);
        }
        self.step(1);
    }

    pub(super) fn mark_all(&mut self) {
        self.work.marks = self.visible().iter().map(|e| e.name.clone()).collect();
    }

    pub(super) fn clear_marks(&mut self) {
        self.work.marks.clear();
    }

    /// Sets aside the marked entries, or the one under the cursor, to paste them elsewhere.
    pub(super) fn yank(&mut self, cut: bool) {
        let Some(names) = self.targets() else {
            return;
        };
        let count = names.len();
        self.work.info = Some(if cut {
            t!("yanked_cut", count = count).into_owned()
        } else {
            t!("yanked_copy", count = count).into_owned()
        });
        self.work.register = Some(Register {
            folder: self.folder.clone(),
            names,
            cut,
        });
        self.work.marks.clear();
    }

    pub(super) fn paste(&mut self) {
        let Some(register) = &self.work.register else {
            self.notice = Some(t!("nothing_to_paste").into_owned());
            return;
        };
        let operation = Operation::Paste {
            from: register.folder.clone(),
            to: self.folder.clone(),
            names: register.names.clone(),
            cut: register.cut,
        };
        self.begin(operation, None);
    }

    /// Asks the job to do `operation`; only one at a time.
    pub(in crate::panel) fn begin(&mut self, operation: Operation, after: Option<String>) {
        if self.work.inflight.is_some() {
            self.notice = Some(t!("operating").into_owned());
            return;
        }
        self.work.inflight = Some(operation.clone());
        if self.send(Command::Operate { operation }) {
            self.work.after = after;
            self.work.info = Some(t!("working").into_owned());
        } else {
            self.work.inflight = None;
        }
    }

    /// The job did, or could not do, what was asked.
    pub(super) fn operated(&mut self, result: Result<Report, String>) {
        let operation = self.work.inflight.take();
        self.work.info = None;
        let after = self.work.after.take();
        match result {
            Ok(report) => {
                if report.done > 0 {
                    self.selected = after.or(self.selected.take());
                }
                self.finished(operation.as_ref(), &report);
            }
            Err(reason) => self.notice = Some(t!("refused", error = reason).into_owned()),
        }
        self.work.marks.clear();
        self.reload();
    }

    fn finished(&mut self, operation: Option<&Operation>, report: &Report) {
        if report.failed > 0 {
            let why = report.told.join("; ");
            self.notice = Some(t!("some_failed", failed = report.failed, why = why).into_owned());
        } else if matches!(operation, Some(Operation::Paste { cut: true, .. })) {
            self.work.register = None;
        }
        if report.done > 0 {
            self.work.info = operation.map(|o| done_text(o, report.done));
        }
    }
}

fn done_text(operation: &Operation, done: usize) -> String {
    match operation {
        Operation::Create { .. } => t!("done_create").into_owned(),
        Operation::Rename { .. } => t!("done_rename").into_owned(),
        Operation::Paste { cut: false, .. } => t!("done_copy", count = done).into_owned(),
        Operation::Paste { cut: true, .. } => t!("done_move", count = done).into_owned(),
        Operation::Trash { .. } => t!("done_trash", count = done).into_owned(),
        Operation::Remove { .. } => t!("done_remove", count = done).into_owned(),
        Operation::Restore { .. } => t!("done_restore", count = done).into_owned(),
        Operation::Empty => t!("done_empty", count = done).into_owned(),
    }
}
