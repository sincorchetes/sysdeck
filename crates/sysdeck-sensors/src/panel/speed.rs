//! The speed of a fan, typed in a box: a percent, or `auto` to give it back to the chip.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::fan::MIN_PERCENT;
use sysdeck_panel::{LineForm, LineOutcome};

use super::SensorsPanel;
use crate::job::Command;

impl SensorsPanel {
    /// Opens the box for the speed of the fan under the cursor.
    pub(super) fn ask_speed(&mut self) {
        let Some(fan) = self.fan() else {
            self.notice = Some((t!("no_fan_control").into_owned(), false));
            return;
        };
        let label = self.current().map(|s| s.label.clone()).unwrap_or_default();
        let question = t!("fan_question", fan = label, min = MIN_PERCENT);
        self.form = Some((fan.id.clone(), LineForm::new(t!("fan_title"), question)));
    }

    /// A key while the box is open.
    pub(super) fn type_in(&mut self, code: KeyCode) {
        let Some((fan, form)) = self.form.as_mut() else {
            return;
        };
        let fan = fan.clone();
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.form = None,
            LineOutcome::Submit(text) => {
                self.form = None;
                self.order(fan, &text);
            }
        }
    }

    /// What was typed: a speed in percent, or `auto` to give the fan back to the chip.
    fn order(&mut self, fan: String, text: &str) {
        let command = if matches!(text.to_lowercase().as_str(), "auto" | "a") {
            Command::Release { fan }
        } else {
            match text.trim_end_matches('%').trim().parse::<u8>() {
                Ok(percent) if (MIN_PERCENT..=100).contains(&percent) => {
                    Command::Speed { fan, percent }
                }
                _ => {
                    self.notice = Some((t!("fan_range", min = MIN_PERCENT).into_owned(), false));
                    return;
                }
            }
        };
        if self.commands.try_send(command).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }
}
