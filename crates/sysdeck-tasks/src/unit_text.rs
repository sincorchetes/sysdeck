//! The words of the menu of actions on a unit and of what came of one.

use ratatui::{style::Style, text::Line};
use rust_i18n::t;
use sysdeck_core::{
    dbus::{UnitAction, UnitError, UnitKind},
    limit::Limit,
};
use sysdeck_panel::{human_bytes, palette};

use crate::{
    menu::Choice,
    unit_action::{Change, UnitOutcome, UnitTarget},
    unit_name,
};

impl Choice for UnitAction {
    type Target = UnitTarget;

    /// Only what applies to the kind of unit: a slice is not offered a restart.
    fn choices(target: &UnitTarget) -> Vec<UnitAction> {
        let kind = UnitKind::of(&target.name);
        let offered = |action: &UnitAction| kind.is_some_and(|kind| action.offered_for(kind));
        UnitAction::ALL.into_iter().filter(offered).collect()
    }

    fn needs_confirmation(self) -> bool {
        UnitAction::needs_confirmation(self)
    }

    fn label(self) -> String {
        format!(" {:<8} {}", verb(self), description(self))
    }

    fn title(target: &UnitTarget) -> String {
        t!("unit.title", name = unit_name::pretty(&target.name)).into_owned()
    }

    fn question(self, target: &UnitTarget) -> String {
        let name = unit_name::pretty(&target.name);
        let name = name.as_str();
        match self {
            UnitAction::Restart => t!("unit.ask.restart", name = name),
            UnitAction::Reload => t!("unit.ask.reload", name = name),
            UnitAction::Stop => t!("unit.ask.stop", name = name),
            UnitAction::Freeze => t!("unit.ask.freeze", name = name),
            UnitAction::Thaw => t!("unit.ask.thaw", name = name),
            UnitAction::Kill => t!("unit.ask.kill", name = name),
        }
        .into_owned()
    }

    fn help_choose() -> String {
        t!("unit.help_choose").into_owned()
    }

    fn help_confirm() -> String {
        t!("unit.help_confirm").into_owned()
    }
}

/// The action as one word.
fn verb(action: UnitAction) -> String {
    match action {
        UnitAction::Restart => t!("unit.verb.restart"),
        UnitAction::Reload => t!("unit.verb.reload"),
        UnitAction::Stop => t!("unit.verb.stop"),
        UnitAction::Freeze => t!("unit.verb.freeze"),
        UnitAction::Thaw => t!("unit.verb.thaw"),
        UnitAction::Kill => t!("unit.verb.kill"),
    }
    .into_owned()
}

/// What the action does, in a few words.
fn description(action: UnitAction) -> String {
    match action {
        UnitAction::Restart => t!("unit.what.restart"),
        UnitAction::Reload => t!("unit.what.reload"),
        UnitAction::Stop => t!("unit.what.stop"),
        UnitAction::Freeze => t!("unit.what.freeze"),
        UnitAction::Thaw => t!("unit.what.thaw"),
        UnitAction::Kill => t!("unit.what.kill"),
    }
    .into_owned()
}

/// What a limit does, as it is told in the outcome: `MemoryMax set to 2.0 GiB`.
pub fn limit_words(limit: Limit) -> String {
    let kind = limit.kind.property();
    match limit.value {
        None => t!("limit.removed", kind = kind),
        Some(value) if limit.kind.is_memory() => {
            t!("limit.set", kind = kind, value = human_bytes(value))
        }
        Some(value) => t!("limit.set", kind = kind, value = value),
    }
    .into_owned()
}

/// The line above the tree about the last change: green when systemd took the request,
/// red when not.
pub fn outcome_line(outcome: &UnitOutcome) -> Line<'static> {
    let name = unit_name::pretty(&outcome.target.name);
    let name = name.as_str();
    let action = match outcome.change {
        Change::Action(action) => verb(action),
        Change::Limit(limit) => limit_words(limit),
    };
    match &outcome.result {
        Ok(()) => Line::styled(
            match outcome.change {
                Change::Action(_) => t!("unit_outcome.done", name = name, action = action),
                Change::Limit(_) => t!("unit_outcome.limit_done", name = name, limit = action),
            }
            .into_owned(),
            Style::new().fg(palette::good()),
        ),
        Err(error) => {
            let text = match error {
                UnitError::NotOffered => {
                    t!("unit_outcome.not_offered", name = name, action = action)
                }
                UnitError::Gone => t!("unit_outcome.gone", name = name, action = action),
                UnitError::Denied => t!("unit_outcome.denied", name = name, action = action),
                UnitError::Failed(reason) => t!(
                    "unit_outcome.failed",
                    name = name,
                    action = action,
                    reason = reason
                ),
            };
            Line::styled(text.into_owned(), Style::new().fg(palette::bad()))
        }
    }
}

#[cfg(test)]
mod tests;
