//! Key handling for `YesNo`, `ConfirmId`, and `Logs` modals in the Containers panel.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineOutcome, OptionOutcome};

use super::{ContainersPanel, Modal, PendingConfirm};
use crate::{backend::Action, job::Request, safety::TargetPin};

const LOG_PAGE: isize = 12;

impl ContainersPanel {
    pub(super) fn modal_key(&mut self, code: KeyCode) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            Modal::YesNo { pending, mut form } => {
                if form.handle_key(code) == OptionOutcome::Apply {
                    match pending {
                        PendingConfirm::Backend(action) => {
                            self.send(Request::Act(action), Some("acting"));
                        }
                        PendingConfirm::TerminalCommand(cmd) => {
                            self.pending_command = Some(cmd);
                            self.notice = Some((t!("command_ready").into_owned(), true));
                        }
                    }
                }
            }
            Modal::ConfirmId {
                expected,
                pin,
                is_image,
                mut form,
            } => match form.handle_key(code) {
                LineOutcome::Open => {
                    self.modal = Some(Modal::ConfirmId {
                        expected,
                        pin,
                        is_image,
                        form,
                    });
                }
                LineOutcome::Cancelled => {
                    self.notice = Some((t!("confirm_cancelled").into_owned(), false));
                }
                LineOutcome::Submit(typed) => {
                    if !typed.trim().eq_ignore_ascii_case(&expected) {
                        self.notice = Some((
                            t!("confirm_not_typed", expected = expected).into_owned(),
                            false,
                        ));
                    } else if !self.removable_still_valid(&pin, is_image) {
                        self.notice =
                            Some((t!("target_changed", token = expected).into_owned(), false));
                    } else {
                        let act = if is_image {
                            Action::RemoveImage(pin)
                        } else {
                            Action::RemoveContainer(pin)
                        };
                        self.send(Request::Act(act), Some("acting"));
                    }
                }
            },
            Modal::Logs {
                name,
                lines,
                mut at,
                scroll,
            } => {
                let last = lines.len().saturating_sub(1);
                match code {
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('l') => return,
                    KeyCode::Down | KeyCode::Char('j') => at = (at + 1).min(last),
                    KeyCode::Up | KeyCode::Char('k') => at = at.saturating_sub(1),
                    KeyCode::PageDown => at = at.saturating_add_signed(LOG_PAGE).min(last),
                    KeyCode::PageUp => at = at.saturating_add_signed(-LOG_PAGE).min(last),
                    KeyCode::Home | KeyCode::Char('g') => at = 0,
                    KeyCode::End | KeyCode::Char('G') => at = last,
                    _ => {}
                }
                self.modal = Some(Modal::Logs {
                    name,
                    lines,
                    at,
                    scroll,
                });
            }
        }
    }

    fn removable_still_valid(&self, pin: &TargetPin, is_image: bool) -> bool {
        let Some(snap) = &self.snapshot else {
            return false;
        };
        if is_image {
            snap.image(&pin.id)
                .is_some_and(|img| !snap.image_used_by_any(img))
        } else {
            snap.container(&pin.id).is_some_and(|c| c.is_stopped())
        }
    }
}
