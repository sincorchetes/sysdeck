//! What the panel shows.

use sysdeck_core::units::{ServiceEntry, TimerEntry};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub services: Vec<ServiceEntry>,
    pub timers: Vec<TimerEntry>,
}

/// Which services are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    #[default]
    All,
    Running,
    Failed,
    Enabled,
    Disabled,
}

impl Show {
    pub const ALL: [Show; 5] = [
        Show::All,
        Show::Running,
        Show::Failed,
        Show::Enabled,
        Show::Disabled,
    ];

    pub fn next(self) -> Show {
        let at = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    pub fn key(self) -> &'static str {
        match self {
            Show::All => "show_all",
            Show::Running => "show_running",
            Show::Failed => "show_failed",
            Show::Enabled => "show_enabled",
            Show::Disabled => "show_disabled",
        }
    }

    pub fn takes(self, service: &ServiceEntry) -> bool {
        use sysdeck_core::dbus::UnitState;
        match self {
            Show::All => true,
            Show::Running => service.active == UnitState::Active,
            Show::Failed => service.active == UnitState::Failed,
            Show::Enabled => service.is_enabled(),
            Show::Disabled => service.enabled.as_deref() == Some("disabled"),
        }
    }
}
