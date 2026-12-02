//! The curves: a fan that follows the temperature of the machine instead of one speed.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::fan::curve::PRESETS;
use sysdeck_panel::{LineForm, LineOutcome};

use super::SensorsPanel;
use crate::job::Command;

impl SensorsPanel {
    /// Opens the box for the curve of the fan under the cursor.
    pub(super) fn ask_curve(&mut self) {
        let Some(fan) = self.fan() else {
            self.notice = Some((t!("no_fan_control").into_owned(), false));
            return;
        };
        let label = self.current().map(|s| s.label.clone()).unwrap_or_default();
        let question = t!("curve_question", fan = label, names = PRESETS.join(", "));
        self.curve_form = Some((fan.id.clone(), LineForm::new(t!("curve_title"), question)));
    }

    /// A key while the box of the curve is open.
    pub(super) fn type_in_curve(&mut self, code: KeyCode) {
        let Some((fan, form)) = self.curve_form.as_mut() else {
            return;
        };
        let fan = fan.clone();
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.curve_form = None,
            LineOutcome::Submit(text) => {
                self.curve_form = None;
                self.order_curve(fan, &text);
            }
        }
    }

    /// What was typed: the name of a curve, or `auto` to give the fan back to the chip.
    fn order_curve(&mut self, fan: String, text: &str) {
        let name = text.trim().to_lowercase();
        let command = if matches!(name.as_str(), "auto" | "a") {
            Command::Release { fan }
        } else if PRESETS.contains(&name.as_str()) {
            Command::Curve { fan, preset: name }
        } else {
            let names = PRESETS.join(", ");
            self.notice = Some((t!("curve_unknown", names = names).into_owned(), false));
            return;
        };
        if self.commands.try_send(command).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }

    /// The curve the fan under the cursor follows, if it follows one.
    pub(crate) fn curve_of_fan(&self) -> Option<&str> {
        let fan = self.fan()?;
        self.curves
            .iter()
            .find(|(id, _)| *id == fan.id)
            .map(|(_, name)| name.as_str())
    }
}
