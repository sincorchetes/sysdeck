//! The passwords NetworkManager asks for while a VPN connects: each request is a question
//! that waits its turn, is shown in a box, and is answered or refused.

use crossterm::event::KeyCode;
use sysdeck_core::secrets::Question;
use sysdeck_panel::{SecretForm, SecretOutcome};

use super::WifiPanel;

/// Questions kept waiting. NetworkManager asks one at a time for each connection, so more
/// than this is a sign that something is wrong, and the rest are refused.
pub(super) const MOST_WAITING: usize = 4;

impl WifiPanel {
    /// A request arrived: it waits its turn, or is refused if too many are waiting.
    pub(super) fn ask(&mut self, question: Question) {
        if self.asking.len() >= MOST_WAITING {
            return question.refuse();
        }
        self.asking.push_back(question);
        self.next_question();
    }

    /// Drops what NetworkManager gave up on, and shows the next question if none is shown.
    pub(super) fn next_question(&mut self) {
        if self
            .secret
            .as_ref()
            .is_some_and(|(question, _)| question.is_cancelled())
        {
            self.secret = None;
        }
        self.asking.retain(|question| !question.is_cancelled());
        if self.secret.is_none()
            && let Some(question) = self.asking.pop_front()
        {
            let form = SecretForm::new(
                question.connection.clone(),
                question.message.clone(),
                question.fields.clone(),
            );
            self.secret = Some((question, form));
        }
    }

    pub(super) fn answer_secret(&mut self, code: KeyCode) {
        let Some((_, form)) = self.secret.as_mut() else {
            return;
        };
        let outcome = form.handle_key(code);
        match outcome {
            SecretOutcome::Open => {}
            SecretOutcome::Cancelled | SecretOutcome::Submit(_) => {
                if let Some((question, _)) = self.secret.take() {
                    match outcome {
                        SecretOutcome::Submit(values) => question.answer(values),
                        _ => question.refuse(),
                    }
                }
                self.next_question();
            }
        }
    }
}
