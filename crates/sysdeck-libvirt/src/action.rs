//! What can be done to a machine, and in which state it makes sense.

use crate::state::DomainState;

/// A change of the life of a machine. Nothing here edits its definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Start,
    /// Asks the guest to power off (ACPI); the guest may refuse or ignore it.
    Shutdown,
    /// Cuts the power: whatever the guest had not written is lost.
    ForceOff,
    Reboot,
    /// Pauses the guest in memory.
    Suspend,
    Resume,
    /// Start at every boot of the host, or not.
    Autostart(bool),
}

impl Action {
    /// Whether it makes sense for a machine in `state`. Asked before anything is sent.
    pub fn allowed_in(self, state: DomainState) -> bool {
        use DomainState::{Blocked, Crashed, Paused, PmSuspended, Running, ShutOff, ShuttingDown};
        match self {
            Self::Start => matches!(state, ShutOff | Crashed),
            Self::Shutdown | Self::Reboot | Self::Suspend => {
                matches!(state, Running | Blocked)
            }
            Self::ForceOff => matches!(
                state,
                Running | Blocked | Paused | ShuttingDown | Crashed | PmSuspended
            ),
            Self::Resume => matches!(state, Paused),
            Self::Autostart(_) => true,
        }
    }

    /// Loses data or cannot be taken back: the panel asks first and names the machine.
    pub fn needs_confirmation(self) -> bool {
        matches!(self, Self::ForceOff)
    }

    /// The key of the translated name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Shutdown => "shutdown",
            Self::ForceOff => "force_off",
            Self::Reboot => "reboot",
            Self::Suspend => "suspend",
            Self::Resume => "resume",
            Self::Autostart(true) => "autostart_on",
            Self::Autostart(false) => "autostart_off",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DomainState::*;

    const ALL: [DomainState; 8] = [
        Unknown,
        Running,
        Blocked,
        Paused,
        ShuttingDown,
        ShutOff,
        Crashed,
        PmSuspended,
    ];

    fn states(action: Action) -> Vec<DomainState> {
        ALL.into_iter().filter(|s| action.allowed_in(*s)).collect()
    }

    #[test]
    fn each_action_is_allowed_only_where_it_makes_sense() {
        assert_eq!(states(Action::Start), [ShutOff, Crashed]);
        assert_eq!(states(Action::Shutdown), [Running, Blocked]);
        assert_eq!(states(Action::Reboot), [Running, Blocked]);
        assert_eq!(states(Action::Suspend), [Running, Blocked]);
        assert_eq!(states(Action::Resume), [Paused]);
        assert_eq!(
            states(Action::ForceOff),
            [Running, Blocked, Paused, ShuttingDown, Crashed, PmSuspended]
        );
        assert_eq!(states(Action::Autostart(true)), ALL);
        assert_eq!(states(Action::Autostart(false)), ALL);
    }

    #[test]
    fn only_the_force_off_asks_first() {
        assert!(Action::ForceOff.needs_confirmation());
        for action in [
            Action::Start,
            Action::Shutdown,
            Action::Reboot,
            Action::Suspend,
            Action::Resume,
            Action::Autostart(true),
        ] {
            assert!(!action.needs_confirmation());
        }
    }

    #[test]
    fn every_action_has_its_own_key() {
        let all = [
            Action::Start,
            Action::Shutdown,
            Action::ForceOff,
            Action::Reboot,
            Action::Suspend,
            Action::Resume,
            Action::Autostart(true),
            Action::Autostart(false),
        ];
        let mut keys: Vec<_> = all.iter().map(|a| a.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all.len());
    }
}
