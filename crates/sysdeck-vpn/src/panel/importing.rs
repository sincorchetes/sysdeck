//! What the `i` key does: asks where the file of a VPN is, and sends the path to the job,
//! which reads it, so what is in the file never passes through the panel.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome};

use super::VpnPanel;
use crate::nm::{Command, Report};

impl VpnPanel {
    pub(super) fn ask_for_file(&mut self) {
        self.importing = Some(LineForm::new(t!("import_title"), t!("import_question")));
    }

    pub(super) fn answer_path(&mut self, code: KeyCode) {
        let Some(form) = self.importing.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.importing = None,
            LineOutcome::Submit(path) => {
                self.importing = None;
                self.send(Command::Import { path, keep: false });
            }
        }
    }

    /// A VPN was made from the file: the cursor goes to it, and what was left out is said.
    pub(super) fn imported(&mut self, result: Result<Report, String>) {
        self.pending = self.pending.saturating_sub(1);
        match result {
            Ok(report) => {
                self.selected = Some(report.profile);
                self.info = Some(if report.ignored.is_empty() {
                    t!("imported", name = report.name).into_owned()
                } else {
                    let ignored = report.ignored.join(", ");
                    t!("imported_but", name = report.name, ignored = ignored).into_owned()
                });
            }
            Err(reason) => self.notice = Some(reason),
        }
    }
}
