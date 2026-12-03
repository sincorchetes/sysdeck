//! The savings of a laptop (USB autosuspend, SATA link power): the lines that show them and the
//! key that switches the one under the cursor.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_panel::palette;

use crate::{
    model::{Saving, SavingState},
    panel::PowerPanel,
    power::Command,
};

fn label(saving: Saving) -> (String, String) {
    match saving {
        Saving::UsbAutosuspend => (
            t!("saving_usb").into_owned(),
            t!("what_saving_usb").into_owned(),
        ),
        Saving::SataLinkPower => (
            t!("saving_sata").into_owned(),
            t!("what_saving_sata").into_owned(),
        ),
    }
}

/// One saving as a line: a mark that is filled when it is on, and half when only some of
/// the devices are.
pub(crate) fn line(saving: Saving, state: SavingState, under_cursor: bool) -> Line<'static> {
    let (mark, word) = match state {
        SavingState::On => ("\u{25cf}", t!("saving_on")),
        SavingState::Off => ("\u{25cb}", t!("saving_off")),
        SavingState::Mixed => ("\u{25d0}", t!("saving_mixed")),
    };
    let on = state == SavingState::On;
    let (name, what) = label(saving);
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
        Span::styled(
            format!("{what}  [{word}]"),
            Style::new().fg(palette::muted()),
        ),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

impl PowerPanel {
    /// Switches the saving under the cursor: off if it is fully on, on otherwise.
    pub(crate) fn toggle_saving(&mut self, saving: Saving) {
        let state = self
            .snapshot()
            .and_then(|s| s.system.as_ref())
            .and_then(|s| s.savings.iter().find(|(s, _)| *s == saving))
            .map(|(_, state)| *state);
        if let Some(state) = state {
            let on = state != SavingState::On;
            self.send(Command::SetSaving { saving, on });
        }
    }
}

#[cfg(test)]
mod tests;
