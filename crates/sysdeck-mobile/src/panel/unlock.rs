//! What the `u` key does: asks for the PIN of the SIM of the modem under the cursor and
//! gives it to the SIM.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{SecretForm, SecretOutcome};

use super::MobilePanel;
use crate::{
    model::{Lock, Pin, Row},
    nm::Command,
};

/// The box where the PIN is typed and the SIM it is for.
pub(crate) struct PinForm {
    form: SecretForm,
    sim: String,
}

impl PinForm {
    pub(super) fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        self.form.draw(frame, area);
    }
}

impl MobilePanel {
    /// Opens the box for the PIN of the modem under the cursor, if its SIM wants one.
    pub(super) fn ask_for_pin(&mut self) {
        let Some(Row::Modem(at)) = self.current() else {
            return;
        };
        let Some(modem) = self.modem(at) else {
            return;
        };
        let reason = match (modem.lock, &modem.sim) {
            (Lock::Puk, _) => "sim_needs_puk",
            (Lock::Pin, Some(_)) => "",
            (Lock::Pin, None) => "sim_unknown",
            _ => "sim_not_locked",
        };
        if !reason.is_empty() {
            self.notice = Some(t!(reason).into_owned());
            return;
        }
        let sim = modem.sim.clone().unwrap_or_default();
        let form = SecretForm::new(modem.name.clone(), None, vec![t!("pin_label").into_owned()]);
        self.pin_form = Some(PinForm { form, sim });
    }

    pub(super) fn answer_pin(&mut self, code: KeyCode) {
        let Some(pin_form) = self.pin_form.as_mut() else {
            return;
        };
        match pin_form.form.handle_key(code) {
            SecretOutcome::Open => {}
            SecretOutcome::Cancelled => self.pin_form = None,
            SecretOutcome::Submit(values) => {
                let sim = std::mem::take(&mut pin_form.sim);
                self.pin_form = None;
                match values.first().and_then(|text| Pin::new(text.expose())) {
                    Some(pin) => self.send(Command::Unlock { sim, pin }),
                    None => self.notice = Some(t!("profile_bad_pin").into_owned()),
                }
            }
        }
    }
}
