//! Switching SELinux between enforcing and permissive: asking first, and what the answer does.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::security::mac::Mac;

use super::AccessControlPanel;
use crate::job::Request;

/// A change waiting for a yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    /// The mode it would leave SELinux in.
    pub enforcing: bool,
    /// The mode SELinux had when the user asked, which the service checks again.
    pub seen: bool,
}

impl AccessControlPanel {
    /// The mode SELinux has in what was read, if it is what runs.
    fn selinux_enforcing(&self) -> Option<bool> {
        match self.seen.as_ref()?.status.mac {
            Mac::SeLinux { enforcing } => Some(enforcing),
            _ => None,
        }
    }

    /// `m`: asks whether to switch to the other mode. Nothing happens without SELinux.
    pub(super) fn ask_mode(&mut self) {
        self.notice = None;
        if let Some(seen) = self.selinux_enforcing() {
            self.pending = Some(Pending {
                enforcing: !seen,
                seen,
            });
        }
    }

    /// While the question is open every key is its answer: `y` is yes, anything else is no.
    pub(super) fn answer(&mut self, code: KeyCode) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if code != KeyCode::Char('y') {
            return;
        }
        let request = Request::SetMode {
            enforcing: pending.enforcing,
            seen: pending.seen,
        };
        if self.asks.try_send(request).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }
}
