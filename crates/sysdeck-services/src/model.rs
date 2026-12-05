//! What the panel shows.

use sysdeck_core::{
    boot::{Link, Summary},
    units::{ServiceEntry, Targets, TimerEntry},
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The services of the system's manager and of the user's, each marked.
    pub services: Vec<ServiceEntry>,
    pub timers: Vec<TimerEntry>,
    pub system: Option<Targets>,
    pub user: Option<Targets>,
}

/// Why a manager's boot took what it took.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    /// None while the boot has not finished.
    pub summary: Option<Summary>,
    /// The units that took time to start, the slowest first.
    pub blame: Vec<(String, u64)>,
    /// What held the default target up, from it backwards.
    pub chain: Vec<Link>,
}

/// Whose services are listed. The user's own are what a person meets first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    User,
    System,
    All,
}

impl Scope {
    pub fn next(self) -> Scope {
        match self {
            Scope::User => Scope::System,
            Scope::System => Scope::All,
            Scope::All => Scope::User,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Scope::User => "scope_user",
            Scope::System => "scope_system",
            Scope::All => "scope_all",
        }
    }

    pub fn takes(self, user: bool) -> bool {
        match self {
            Scope::User => user,
            Scope::System => !user,
            Scope::All => true,
        }
    }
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
