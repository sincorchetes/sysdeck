//! The state of a domain, as libvirt numbers it (`virDomainState`).

use crate::error::HvError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DomainState {
    /// libvirt's `NOSTATE`: it does not know.
    Unknown,
    Running,
    Blocked,
    Paused,
    ShuttingDown,
    ShutOff,
    Crashed,
    PmSuspended,
}

impl DomainState {
    /// A code outside libvirt's list is a reply that is wrong, not a new state to guess at.
    pub fn from_code(code: i32) -> Result<Self, HvError> {
        match code {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::Running),
            2 => Ok(Self::Blocked),
            3 => Ok(Self::Paused),
            4 => Ok(Self::ShuttingDown),
            5 => Ok(Self::ShutOff),
            6 => Ok(Self::Crashed),
            7 => Ok(Self::PmSuspended),
            _ => Err(HvError::Malformed("a domain state libvirt does not have")),
        }
    }

    /// The key of the translated name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Running => "running",
            Self::Blocked => "blocked",
            Self::Paused => "paused",
            Self::ShuttingDown => "shutting_down",
            Self::ShutOff => "shut_off",
            Self::Crashed => "crashed",
            Self::PmSuspended => "pm_suspended",
        }
    }

    /// Has a guest in memory, so that a hard stop loses something.
    pub fn is_active(self) -> bool {
        !matches!(self, Self::ShutOff | Self::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_libvirt_code_has_its_state() {
        let states: Vec<DomainState> = (0..=7)
            .map(|code| DomainState::from_code(code).unwrap())
            .collect();
        assert_eq!(states[1], DomainState::Running);
        assert_eq!(states[3], DomainState::Paused);
        assert_eq!(states[5], DomainState::ShutOff);
        assert_eq!(states[6], DomainState::Crashed);
        let mut keys: Vec<&str> = states.iter().map(|s| s.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 8);
    }

    #[test]
    fn a_code_libvirt_does_not_have_is_an_error() {
        for code in [-1, 8, 99, i32::MAX, i32::MIN] {
            assert!(DomainState::from_code(code).is_err(), "{code}");
        }
    }

    #[test]
    fn only_a_domain_with_a_guest_is_active() {
        assert!(DomainState::Running.is_active());
        assert!(DomainState::Paused.is_active());
        assert!(DomainState::Crashed.is_active());
        assert!(DomainState::PmSuspended.is_active());
        assert!(DomainState::Blocked.is_active());
        assert!(DomainState::ShuttingDown.is_active());
        assert!(!DomainState::ShutOff.is_active());
        assert!(!DomainState::Unknown.is_active());
    }
}
