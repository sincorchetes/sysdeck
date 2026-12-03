//! How the battery is charged (full, up to 80 %, bypass): the lines that show the ways this
//! machine takes and what choosing one does.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{model::ChargeMode, panel::PowerPanel, power::Command};

fn label(mode: ChargeMode) -> (String, String) {
    match mode {
        ChargeMode::Full => (
            t!("charge_full").into_owned(),
            t!("what_charge_full").into_owned(),
        ),
        ChargeMode::Limit80 => (
            t!("charge_limit_80").into_owned(),
            t!("what_charge_limit_80").into_owned(),
        ),
        ChargeMode::Bypass => (
            t!("charge_bypass").into_owned(),
            t!("what_charge_bypass").into_owned(),
        ),
    }
}

/// One way of charging as a line: a filled mark when it is the one in use.
pub(crate) fn line(
    mode: ChargeMode,
    active: Option<ChargeMode>,
    under_cursor: bool,
) -> Line<'static> {
    let on = active == Some(mode);
    let mark = if on { "\u{25cf}" } else { "\u{25cb}" };
    let (name, what) = label(mode);
    let line = Line::from(vec![
        Span::styled(
            format!(" {mark} {name:<18}"),
            Style::new()
                .fg(if on {
                    palette::accent()
                } else {
                    palette::text()
                })
                .add_modifier(if on {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
        Span::styled(what, Style::new().fg(palette::muted())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

impl PowerPanel {
    /// Chooses the way of charging under the cursor, unless it is the one in use.
    pub(crate) fn choose_charge(&mut self, mode: ChargeMode) {
        let active = self
            .snapshot()
            .and_then(|s| s.system.as_ref())
            .and_then(|s| s.charge.as_ref())
            .map(|c| c.active);
        if active != Some(Some(mode)) {
            self.send(Command::SetCharge(mode));
        }
    }
}

#[cfg(test)]
mod tests;
