//! Acting on a whole unit of the tree: the unit it is about, how the request reaches
//! systemd, and what came of it.
//!
//! systemd asks polkit itself, so the request is a job of the panel: it may wait for the
//! password, and the key press that confirmed it is the user's deliberate action, which
//! is what lets polkit ask.

use sysdeck_core::{
    dbus::{UnitAction, UnitError, ZbusSystemd},
    limit::Limit,
    usage::UnitUsage,
};
use sysdeck_panel::Job;

use crate::{ID, Message, menu::Menu};

/// The unit an action is for, and which systemd has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitTarget {
    pub name: String,
    /// Whether it is a unit of the user's own systemd, reached over the session bus.
    pub user: bool,
}

impl UnitTarget {
    /// The target for acting on `unit`, in the systemd that has it.
    pub fn of(unit: &UnitUsage) -> Self {
        Self {
            name: unit.name.clone(),
            user: unit.user,
        }
    }
}

/// What is asked of a unit: something done to it, or a limit set on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Action(UnitAction),
    Limit(Limit),
}

/// What came of the last change, shown above the tree until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitOutcome {
    pub target: UnitTarget,
    pub change: Change,
    pub result: Result<(), UnitError>,
}

pub type UnitMenu = Menu<UnitAction>;

/// Starts the work that asks systemd for a change. The program asks systemd; the tests
/// answer by themselves.
pub trait UnitController: Send {
    /// A job that makes `change` on `target` and reports the [`UnitOutcome`] to the panel.
    fn job(&self, target: UnitTarget, change: Change) -> Job;
}

/// Asks the system's systemd over the system bus, or the user's over the session bus.
pub struct ViaSystemd;

impl UnitController for ViaSystemd {
    fn job(&self, target: UnitTarget, change: Change) -> Job {
        Job::new(ID, move |out| async move {
            let result = match connect(target.user).await {
                Ok(systemd) => through(&systemd, &target, change).await,
                Err(e) => Err(UnitError::Failed(e.to_string())),
            };
            out.send(Message::UnitActed(UnitOutcome {
                target,
                change,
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
    change: Change,
) -> Result<(), UnitError> {
    match change {
        Change::Action(action) => systemd.control(&target.name, action, true).await,
        Change::Limit(limit) => systemd.limit(&target.name, limit, true).await,
    }
}

#[cfg(test)]
mod tests;
