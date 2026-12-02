//! The words of the niceness menu and of what came of a change.

use ratatui::{style::Style, text::Line};
use rust_i18n::t;
use sysdeck_core::host::priority::{Nice, PriorityError};
use sysdeck_panel::palette;

use crate::{menu::Choice, nice::NiceOutcome, signals::Target};

impl Choice for Nice {
    type Target = Target;

    fn choices(_: &Target) -> Vec<Nice> {
        Nice::ALL.to_vec()
    }

    fn needs_confirmation(self) -> bool {
        Nice::needs_confirmation(self)
    }

    fn label(self) -> String {
        format!(" {:>3}  {}", self.value(), description(self))
    }

    fn title(target: &Target) -> String {
        t!("nice.title", pid = target.pid, name = target.name).into_owned()
    }

    fn question(self, target: &Target) -> String {
        t!(
            "nice.confirm",
            nice = self.value(),
            pid = target.pid,
            name = target.name
        )
        .into_owned()
    }

    fn help_choose() -> String {
        t!("nice.help_choose").into_owned()
    }

    fn help_confirm() -> String {
        t!("nice.help_confirm").into_owned()
    }
}

/// What the niceness means, in a few words.
fn description(nice: Nice) -> String {
    match nice.value() {
        -20 => t!("nice.level.highest"),
        -15..=-11 => t!("nice.level.very_high"),
        -10..=-6 => t!("nice.level.high"),
        -5..=-1 => t!("nice.level.above_normal"),
        0 => t!("nice.level.normal"),
        1..=5 => t!("nice.level.below_normal"),
        6..=10 => t!("nice.level.low"),
        11..=15 => t!("nice.level.very_low"),
        _ => t!("nice.level.lowest"),
    }
    .into_owned()
}

/// The line above the table about the last change: green when made, red when not.
pub fn outcome_line(outcome: &NiceOutcome) -> Line<'static> {
    let (pid, name) = (outcome.target.pid, outcome.target.name.as_str());
    match &outcome.result {
        Ok(()) => Line::styled(
            t!(
                "nice_outcome.set",
                nice = outcome.nice.value(),
                pid = pid,
                name = name
            )
            .into_owned(),
            Style::new().fg(palette::good()),
        ),
        Err(error) => {
            let text = match error {
                PriorityError::Gone => t!("nice_outcome.gone", pid = pid, name = name),
                PriorityError::NotPermitted => {
                    t!("nice_outcome.not_permitted", pid = pid, name = name)
                }
                PriorityError::Denied => t!("nice_outcome.denied", pid = pid, name = name),
                PriorityError::Failed(reason) => {
                    t!(
                        "nice_outcome.failed",
                        pid = pid,
                        name = name,
                        reason = reason
                    )
                }
            };
            Line::styled(text.into_owned(), Style::new().fg(palette::bad()))
        }
    }
}

#[cfg(test)]
mod tests;
