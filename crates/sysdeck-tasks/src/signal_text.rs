//! The words of the signal menu and of what came of a signal.

use ratatui::{style::Style, text::Line};
use rust_i18n::t;
use sysdeck_core::host::signal::{Signal, SignalError};
use sysdeck_panel::palette;

use crate::{
    menu::Choice,
    signals::{Outcome, Target},
};

impl Choice for Signal {
    type Target = Target;

    fn choices(_: &Target) -> Vec<Signal> {
        Signal::ALL.to_vec()
    }

    fn needs_confirmation(self) -> bool {
        Signal::needs_confirmation(self)
    }

    fn label(self) -> String {
        format!(" {:<8} {}", self.name(), description(self))
    }

    fn title(target: &Target) -> String {
        t!("signal.title", pid = target.pid, name = target.name).into_owned()
    }

    fn question(self, target: &Target) -> String {
        t!(
            "signal.confirm",
            signal = self.name(),
            pid = target.pid,
            name = target.name
        )
        .into_owned()
    }

    fn help_choose() -> String {
        t!("signal.help_choose").into_owned()
    }

    fn help_confirm() -> String {
        t!("signal.help_confirm").into_owned()
    }
}

/// What the signal does, in a few words.
pub fn description(signal: Signal) -> String {
    match signal {
        Signal::Term => t!("signal.term"),
        Signal::Kill => t!("signal.kill"),
        Signal::Hup => t!("signal.hup"),
        Signal::Int => t!("signal.int"),
        Signal::Quit => t!("signal.quit"),
        Signal::Stop => t!("signal.stop"),
        Signal::Cont => t!("signal.cont"),
        Signal::Usr1 => t!("signal.usr1"),
        Signal::Usr2 => t!("signal.usr2"),
    }
    .into_owned()
}

/// The line above the table about the last signal: green when it was sent, red when not.
pub fn outcome_line(outcome: &Outcome) -> Line<'static> {
    let signal = outcome.signal.name();
    let (pid, name) = (outcome.target.pid, outcome.target.name.as_str());
    match &outcome.result {
        Ok(()) => Line::styled(
            t!(
                "signal_outcome.sent",
                signal = signal,
                pid = pid,
                name = name
            )
            .into_owned(),
            Style::new().fg(palette::good()),
        ),
        Err(error) => {
            let text = match error {
                SignalError::Gone => t!(
                    "signal_outcome.gone",
                    signal = signal,
                    pid = pid,
                    name = name
                ),
                SignalError::NotPermitted => {
                    t!(
                        "signal_outcome.not_permitted",
                        signal = signal,
                        pid = pid,
                        name = name
                    )
                }
                SignalError::Protected => {
                    t!("signal_outcome.protected", signal = signal, pid = pid)
                }
                SignalError::Denied => t!(
                    "signal_outcome.denied",
                    signal = signal,
                    pid = pid,
                    name = name
                ),
                SignalError::Failed(reason) => t!(
                    "signal_outcome.failed",
                    signal = signal,
                    pid = pid,
                    name = name,
                    reason = reason
                ),
            };
            Line::styled(text.into_owned(), Style::new().fg(palette::bad()))
        }
    }
}

#[cfg(test)]
mod tests;
