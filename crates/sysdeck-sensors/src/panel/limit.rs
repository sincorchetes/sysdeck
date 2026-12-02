//! The power limit of a graphics card, typed in a box: watts inside what the chip supports, or
//! `auto` to give the card its default back.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::gpu_power::{Card, check};
use sysdeck_panel::{LineForm, LineOutcome};

use super::SensorsPanel;
use crate::{job::Command, model::Kind};

impl SensorsPanel {
    /// The card the sensor under the cursor is the power of, if the machine lets its limit be
    /// changed: the sensor `hwmon7/power1` and the card whose chip is `hwmon7` are the same.
    pub(crate) fn card(&self) -> Option<&Card> {
        let (hwmon, name) = self
            .current()
            .filter(|s| s.kind == Kind::Power)?
            .id
            .split_once('/')?;
        name.starts_with("power").then(|| {
            self.snapshot
                .as_ref()?
                .cards
                .iter()
                .find(|c| c.hwmon == hwmon)
        })?
    }

    /// Opens the box for the limit of the card under the cursor.
    pub(super) fn ask_limit(&mut self) {
        let Some(card) = self.card() else {
            self.notice = Some((t!("no_card_control").into_owned(), false));
            return;
        };
        let question = t!("limit_question", min = card.min, max = card.max);
        self.limit_form = Some((card.id.clone(), LineForm::new(t!("limit_title"), question)));
    }

    /// A key while the box is open.
    pub(super) fn type_in_limit(&mut self, code: KeyCode) {
        let Some((card, form)) = self.limit_form.as_mut() else {
            return;
        };
        let card = card.clone();
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.limit_form = None,
            LineOutcome::Submit(text) => {
                self.limit_form = None;
                self.order_limit(&card, &text);
            }
        }
    }

    /// What was typed: watts the chip supports, or `auto` for its default.
    fn order_limit(&mut self, card: &str, text: &str) {
        let command = if matches!(text.trim().to_lowercase().as_str(), "auto" | "a") {
            Command::Unlimit {
                card: card.to_owned(),
            }
        } else {
            let Some(watts) = self.limit_in_range(card, text) else {
                return;
            };
            Command::Limit {
                card: card.to_owned(),
                watts,
            }
        };
        if self.commands.try_send(command).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }

    /// The watts typed, if they are a number inside what the chip says; else says so.
    fn limit_in_range(&mut self, card: &str, text: &str) -> Option<u32> {
        let found = self
            .snapshot
            .as_ref()?
            .cards
            .iter()
            .find(|c| c.id == card)?;
        let typed = text
            .trim()
            .trim_end_matches(['W', 'w'])
            .trim()
            .parse::<u32>()
            .ok();
        match typed.map(|watts| check(found, watts)) {
            Some(Ok(watts)) => Some(watts),
            _ => {
                let (min, max) = (found.min, found.max);
                self.notice = Some((t!("limit_range", min = min, max = max).into_owned(), false));
                None
            }
        }
    }

    /// What the limit of the card under the cursor is, for its detail.
    pub(crate) fn limit_line(&self) -> Option<String> {
        let card = self.card()?;
        let now = card.current.map_or_else(
            || t!("limit_unknown").into_owned(),
            |watts| t!("limit_now", watts = watts).into_owned(),
        );
        Some(format!(
            "{now} · {}",
            t!("limit_bounds", min = card.min, max = card.max)
        ))
    }
}
