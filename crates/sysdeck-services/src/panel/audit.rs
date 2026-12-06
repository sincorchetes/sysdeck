//! The security audit view: what it holds and its keys. It is read only when someone asks.

use crossterm::event::KeyCode;
use sysdeck_core::security::{Audit, Report};
use sysdeck_panel::Scroll;

use super::{PAGE, ServicesPanel, View};
use crate::job::Command;

#[derive(Default)]
pub struct AuditView {
    /// Whose services: the user's own manager, or the system's.
    pub user: bool,
    /// None while it is being read.
    pub result: Option<Result<Audit, String>>,
    pub cursor: usize,
    pub scroll: Scroll,
}

impl AuditView {
    /// The service the cursor is on.
    pub fn selected(&self) -> Option<&Report> {
        self.result
            .as_ref()?
            .as_ref()
            .ok()?
            .reports
            .get(self.cursor)
    }

    fn len(&self) -> usize {
        match &self.result {
            Some(Ok(audit)) => audit.reports.len(),
            _ => 0,
        }
    }

    pub fn step(&mut self, by: isize) {
        let last = self.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    /// An answer for a manager that is no longer shown is dropped.
    pub fn take(&mut self, user: bool, result: Result<Audit, String>) {
        if user == self.user {
            self.result = Some(result);
            self.cursor = 0;
            self.scroll.reset();
        }
    }
}

impl ServicesPanel {
    pub(super) fn toggle_audit(&mut self) {
        if self.view == View::Audit {
            self.view = View::Services;
            return;
        }
        self.view = View::Audit;
        if self.audit.result.is_none() {
            self.read_audit();
        }
    }

    fn read_audit(&mut self) {
        self.audit.result = None;
        self.audit.cursor = 0;
        self.audit.scroll.reset();
        let user = self.audit.user;
        self.send(Command::Audit { user });
    }

    pub(super) fn audit_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.audit.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.audit.step(-1),
            KeyCode::PageDown => self.audit.step(PAGE),
            KeyCode::PageUp => self.audit.step(-PAGE),
            KeyCode::Home => self.audit.step(isize::MIN / 2),
            KeyCode::End => self.audit.step(isize::MAX / 2),
            KeyCode::Char('u') => {
                self.audit.user = !self.audit.user;
                self.read_audit();
            }
            KeyCode::Char('r') => self.read_audit(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_panel::{Focus, PanelView};

    use super::*;
    use crate::{job::Message, panel::tests::panel};

    fn press(panel: &mut ServicesPanel, c: char) {
        panel.handle_key(KeyCode::Char(c), Focus::Work);
    }

    fn sent(panel: &mut ServicesPanel) -> Vec<Command> {
        std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
    }

    fn report(unit: &str) -> Report {
        Report {
            unit: unit.into(),
            exposure: 50,
            open: vec![],
            known: 3,
        }
    }

    #[test]
    fn s_reads_the_audit_once_and_u_reads_the_other_manager() {
        let mut panel = panel();
        press(&mut panel, 's');
        assert_eq!(sent(&mut panel), [Command::Audit { user: false }]);
        panel.apply(Box::new(Message::Audit(false, Ok(Audit::default()))));
        press(&mut panel, 's');
        press(&mut panel, 's');
        assert!(sent(&mut panel).is_empty(), "kept from before");
        press(&mut panel, 'u');
        assert_eq!(sent(&mut panel), [Command::Audit { user: true }]);
        // The late answer about the system is not shown as the user's.
        panel.apply(Box::new(Message::Audit(false, Ok(Audit::default()))));
        assert!(panel.audit.result.is_none());
    }

    #[test]
    fn the_cursor_stays_inside_the_list_and_no_service_is_touched() {
        let mut panel = panel();
        press(&mut panel, 's');
        panel.apply(Box::new(Message::Audit(
            false,
            Ok(Audit {
                reports: vec![report("a.service"), report("b.service")],
                ..Audit::default()
            }),
        )));
        press(&mut panel, 'j');
        press(&mut panel, 'j');
        assert_eq!(panel.audit.selected().unwrap().unit, "b.service");
        press(&mut panel, 'x');
        press(&mut panel, 'r');
        let commands = sent(&mut panel);
        assert!(commands.iter().all(|c| matches!(c, Command::Audit { .. })));
        assert!(panel.pending.is_none());
    }
}
