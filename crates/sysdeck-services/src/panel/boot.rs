//! The boot analysis view: what it holds and its keys. It is read only when someone asks.

use crossterm::event::KeyCode;
use sysdeck_panel::Scroll;

use super::{ServicesPanel, View};
use crate::{job::Command, model::Analysis};

/// Which of the two lists is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Listing {
    #[default]
    Blame,
    Chain,
}

#[derive(Default)]
pub struct BootView {
    /// Whose boot: the user's own manager, or the system's.
    pub user: bool,
    pub listing: Listing,
    /// None while it is being read.
    pub result: Option<Result<Analysis, String>>,
    pub scroll: Scroll,
}

impl BootView {
    /// A notch of the wheel moves three lines.
    pub fn wheel(&mut self, direction: KeyCode) {
        for _ in 0..3 {
            self.scroll.handle_key(direction);
        }
    }

    /// An answer for a manager that is no longer shown is dropped.
    pub fn take(&mut self, user: bool, result: Result<Analysis, String>) {
        if user == self.user {
            self.result = Some(result);
            self.scroll.reset();
        }
    }
}

impl ServicesPanel {
    pub(super) fn toggle_boot(&mut self) {
        if self.view == View::Boot {
            self.view = View::Services;
            return;
        }
        self.view = View::Boot;
        if self.boot.result.is_none() {
            self.read_boot();
        }
    }

    fn read_boot(&mut self) {
        self.boot.result = None;
        self.boot.scroll.reset();
        let user = self.boot.user;
        self.send(Command::Analyze { user });
    }

    pub(super) fn boot_key(&mut self, code: KeyCode) {
        if self.boot.scroll.handle_key(code) {
            return;
        }
        match code {
            KeyCode::Home => self.boot.scroll.reset(),
            KeyCode::Char('c') => {
                self.boot.listing = match self.boot.listing {
                    Listing::Blame => Listing::Chain,
                    Listing::Chain => Listing::Blame,
                };
                self.boot.scroll.reset();
            }
            KeyCode::Char('u') => {
                self.boot.user = !self.boot.user;
                self.read_boot();
            }
            KeyCode::Char('r') => self.read_boot(),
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

    #[test]
    fn a_reads_the_analysis_once_and_u_reads_the_other_manager() {
        let mut panel = panel();
        press(&mut panel, 'a');
        assert_eq!(sent(&mut panel), [Command::Analyze { user: false }]);
        panel.apply(Box::new(Message::Analysis(false, Ok(Analysis::default()))));
        press(&mut panel, 'a');
        press(&mut panel, 'a');
        assert!(sent(&mut panel).is_empty(), "kept from before");
        press(&mut panel, 'u');
        assert_eq!(sent(&mut panel), [Command::Analyze { user: true }]);
        // The late answer about the system is not shown as the user's.
        panel.apply(Box::new(Message::Analysis(false, Ok(Analysis::default()))));
        assert!(panel.boot.result.is_none());
        press(&mut panel, 'x');
        assert!(
            sent(&mut panel).is_empty() && panel.pending.is_none(),
            "no service is touched"
        );
    }
}
