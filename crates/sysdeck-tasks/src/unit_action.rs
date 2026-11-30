//! Acting on a whole unit of the tree: the unit it is about, how the request reaches
//! systemd, and what came of it.
//!
//! systemd asks polkit itself, so the request is a job of the panel: it may wait for the
//! password, and the key press that confirmed it is the user's deliberate action, which
//! is what lets polkit ask.

use sysdeck_core::dbus::{UnitAction, UnitError, ZbusSystemd};
use sysdeck_panel::Job;

use crate::{ID, Message, menu::Menu};

/// The unit an action is for, and which systemd has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitTarget {
    pub name: String,
    /// Whether it is a unit of the user's own systemd, reached over the session bus.
    pub user: bool,
}

/// What came of the last action, shown above the tree until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitOutcome {
    pub target: UnitTarget,
    pub action: UnitAction,
    pub result: Result<(), UnitError>,
}

pub type UnitMenu = Menu<UnitAction>;

/// Starts the work that asks systemd for an action. The program asks systemd; the tests
/// answer by themselves.
pub trait UnitController: Send {
    /// A job that does `action` on `target` and reports the [`UnitOutcome`] to the panel.
    fn job(&self, target: UnitTarget, action: UnitAction) -> Job;
}

/// Asks the system's systemd over the system bus, or the user's over the session bus.
pub struct ViaSystemd;

impl UnitController for ViaSystemd {
    fn job(&self, target: UnitTarget, action: UnitAction) -> Job {
        Job::new(ID, move |out| async move {
            let result = match connect(target.user).await {
                Ok(systemd) => through(&systemd, &target, action).await,
                Err(e) => Err(UnitError::Failed(e.to_string())),
            };
            out.send(Message::UnitActed(UnitOutcome {
                target,
                action,
                result,
            }))
            .await;
        })
    }
}

async fn connect(user: bool) -> zbus::Result<ZbusSystemd> {
    if user {
        ZbusSystemd::session().await
    } else {
        ZbusSystemd::system().await
    }
}

/// Asks `systemd`, letting polkit prompt for a password.
pub(crate) async fn through(
    systemd: &ZbusSystemd,
    target: &UnitTarget,
    action: UnitAction,
) -> Result<(), UnitError> {
    systemd.control(&target.name, action, true).await
}

#[cfg(test)]
mod tests;
